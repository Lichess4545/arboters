use std::time::Duration;

use time::OffsetDateTime;

use crate::game_monitor;
use crate::scheduling::{self, Rounds, Scheduled};

use super::api::PairingSchedule;
use super::league::Tag;
use super::pairing::{CurrentRound, Pairing};
use super::{Heltour, ReadError, Refusal, UpdatePairingError};

const CURRENT_ROUNDS_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum RoundsError {
    #[error("could not read the current rounds from heltour")]
    Read(#[from] ReadError),
    #[error("could not schedule the pairing in heltour")]
    Schedule(#[from] UpdatePairingError),
}

impl Rounds for Heltour {
    type Error = RoundsError;

    async fn current(
        &self,
        league: &game_monitor::League,
        now: OffsetDateTime,
    ) -> Result<Vec<scheduling::Round>, RoundsError> {
        let Some(tag) = Tag::of_monitored(league) else {
            return Ok(Vec::new());
        };
        let rounds = self
            .current_rounds(&tag, now, CURRENT_ROUNDS_TIMEOUT)
            .await?;
        Ok(rounds.into_iter().map(scheduling_round).collect())
    }

    async fn schedule(
        &self,
        league: &game_monitor::League,
        pairing: &scheduling::Pairing,
        at: OffsetDateTime,
    ) -> Result<Scheduled, RoundsError> {
        let Some(tag) = Tag::of_monitored(league) else {
            return Ok(Scheduled::Refused(scheduling::Refusal::NoPairing));
        };
        let schedule = PairingSchedule {
            league: tag,
            white: pairing.white.clone(),
            black: pairing.black.clone(),
            at,
        };
        match self.schedule_pairing(&schedule).await {
            Ok(scheduled) => Ok(Scheduled::As(scheduling_pairing(scheduled))),
            Err(UpdatePairingError::Refused(refusal)) => refused(refusal),
            Err(error) => Err(error.into()),
        }
    }
}

fn scheduling_round(current: CurrentRound) -> scheduling::Round {
    scheduling::Round {
        starts: current.round.starts,
        ends: current.round.ends,
        pairings: current
            .pairings
            .into_iter()
            .map(scheduling_pairing)
            .collect(),
    }
}

fn scheduling_pairing(pairing: Pairing) -> scheduling::Pairing {
    scheduling::Pairing {
        white: pairing.white,
        black: pairing.black,
    }
}

fn refused(refusal: Refusal) -> Result<Scheduled, RoundsError> {
    let refusal = match refusal {
        Refusal::NotFound => scheduling::Refusal::NoPairing,
        Refusal::NoMatchingRounds => scheduling::Refusal::NoCurrentRound,
        Refusal::Ambiguous => scheduling::Refusal::Ambiguous,
        Refusal::GameLinkConflict | Refusal::ResultAlreadySet => {
            return Err(UpdatePairingError::Refused(refusal).into());
        }
    };
    Ok(Scheduled::Refused(refusal))
}
