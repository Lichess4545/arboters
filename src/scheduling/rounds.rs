use time::OffsetDateTime;

use crate::game_monitor::League;
use crate::lichess;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pairing {
    pub white: lichess::UserId,
    pub black: lichess::UserId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub starts: Option<OffsetDateTime>,
    pub ends: Option<OffsetDateTime>,
    pub pairings: Vec<Pairing>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scheduled {
    As(Pairing),
    Refused(Refusal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoPairing,
    NoCurrentRound,
    Ambiguous,
}

pub trait Rounds: Send + Sync + 'static {
    type Error: std::error::Error + Send + Sync + 'static;

    fn current(
        &self,
        league: &League,
        now: OffsetDateTime,
    ) -> impl Future<Output = Result<Vec<Round>, Self::Error>> + Send;

    fn schedule(
        &self,
        league: &League,
        pairing: &Pairing,
        at: OffsetDateTime,
    ) -> impl Future<Output = Result<Scheduled, Self::Error>> + Send;
}
