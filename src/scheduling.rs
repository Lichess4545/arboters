use kameo::error::SendError;
use time::OffsetDateTime;

use crate::chat::Overhear;
use crate::game_monitor::League;

mod date_time;
mod league_choice;
pub mod metrics;
mod players;
mod players_of;
mod replies;
mod rounds;
mod scheduler;
mod words;

pub use players_of::PlayersOf;
pub use rounds::{Pairing, Refusal, Round, Rounds, Scheduled};
pub use scheduler::Scheduler;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameScheduled {
    pub league: League,
    pub pairing: Pairing,
    pub at: OffsetDateTime,
}

#[derive(Debug, thiserror::Error)]
#[error("the scheduler could not overhear the inbox")]
pub struct InboxUnavailable(#[from] SendError<Overhear>);
