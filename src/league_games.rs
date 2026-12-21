mod config;

use std::collections::BTreeSet;
use std::convert::Infallible;

use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::message::{Context, Message, StreamMessage};
use tokio::sync::broadcast;
use url::Url;

use crate::game_monitor::{
    self, Decision, Difference, Draw, Fixture, GameChange, GameEvent, VoidReason, Win,
};
use crate::heltour::{Heltour, PairingResult, PairingUpdate, UpdatePairingError, league};
use crate::telemetry::{actor_name, cause_of};

pub use config::Config;

#[derive(Debug)]
pub struct Reporter {
    heltour: Heltour,
    lichess: Url,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Breach {
    Terms(BTreeSet<Difference>),
    Decision(Decision),
    Void(VoidReason),
}

impl Reporter {
    #[must_use]
    pub const fn new(heltour: Heltour, lichess: Url) -> Self {
        Self { heltour, lichess }
    }

    async fn report(&self, event: &GameEvent) {
        let game = event.game();
        for matched in &event.matched {
            let Some(league) = league::Tag::of_monitored(&matched.league) else {
                continue;
            };
            let result = match judge(&event.change, &matched.fixture) {
                Ok(result) => result,
                Err(breach) => {
                    tracing::info!(game_id = %game.id, league_source = %matched.league.source, league_key = %matched.league.key, ?breach, "game not reported to heltour");
                    continue;
                }
            };
            let update = PairingUpdate {
                league,
                white: game.white.user_id.clone(),
                black: game.black.user_id.clone(),
                game_link: game.id.link(&self.lichess),
                result,
            };
            match self.heltour.update_pairing(&update).await {
                Ok(()) => {
                    tracing::info!(game_id = %game.id, league_source = %matched.league.source, league_key = %matched.league.key, pairing_result = result.map(debug), "game reported to heltour");
                }
                Err(UpdatePairingError::Refused(refusal)) => {
                    tracing::info!(game_id = %game.id, league_source = %matched.league.source, league_key = %matched.league.key, ?refusal, "heltour declined the game");
                }
                Err(error) => {
                    tracing::warn!(error = %error, error.cause = cause_of(&error), game_id = %game.id, league_source = %matched.league.source, league_key = %matched.league.key, "could not report the game to heltour");
                }
            }
        }
    }
}

fn judge(change: &GameChange, fixture: &Fixture) -> Result<Option<PairingResult>, Breach> {
    let broken = broken_terms(fixture, change);
    if !broken.is_empty() {
        return Err(Breach::Terms(broken));
    }
    match change {
        GameChange::Started(_) => Ok(None),
        GameChange::Decided { decision, .. } => result_of(*decision)
            .map(Some)
            .ok_or(Breach::Decision(*decision)),
        GameChange::Void { reason, .. } => Err(Breach::Void(*reason)),
    }
}

fn broken_terms(fixture: &Fixture, change: &GameChange) -> BTreeSet<Difference> {
    let mut differences = fixture.differences_from(change.game());
    differences.remove(&Difference::ColorsFlipped);
    differences
}

const fn result_of(decision: Decision) -> Option<PairingResult> {
    match decision {
        Decision::WhiteWon(win) if counts(win) => Some(PairingResult::WhiteWon),
        Decision::BlackWon(win) if counts(win) => Some(PairingResult::BlackWon),
        Decision::Drawn(draw) if counts_as_draw(draw) => Some(PairingResult::Draw),
        Decision::WhiteWon(_) | Decision::BlackWon(_) | Decision::Drawn(_) => None,
    }
}

const fn counts(win: Win) -> bool {
    match win {
        Win::Checkmate | Win::Resignation | Win::OutOfTime | Win::VariantEnd => true,
        Win::VictoryClaimed | Win::CheatDetected | Win::Unknown => false,
    }
}

const fn counts_as_draw(draw: Draw) -> bool {
    match draw {
        Draw::AgreementOrRule
        | Draw::Stalemate
        | Draw::InsufficientMaterialClaimed
        | Draw::OutOfTime => true,
        Draw::PlayerLeft | Draw::Unknown => false,
    }
}

impl Actor for Reporter {
    type Args = (Self, broadcast::Receiver<GameEvent>);
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        (reporter, events): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        actor_ref.attach_stream(game_monitor::event_stream(events), (), ());
        std::future::ready(Ok(reporter))
    }
}

impl Message<StreamMessage<GameEvent, (), ()>> for Reporter {
    type Reply = ();

    async fn handle(
        &mut self,
        message: StreamMessage<GameEvent, (), ()>,
        _: &mut Context<Self, Self::Reply>,
    ) {
        if let StreamMessage::Next(event) = message {
            self.report(&event).await;
        }
    }
}

#[cfg(test)]
mod tests;
