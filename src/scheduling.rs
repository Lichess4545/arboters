use kameo::error::SendError;

use crate::chat::Overhear;

mod date_time;
mod league_choice;
mod players;
mod replies;
mod rounds;
mod scheduler;
mod words;

pub use rounds::{Pairing, Refusal, Round, Rounds, Scheduled};
pub use scheduler::Scheduler;

#[derive(Debug, thiserror::Error)]
#[error("the scheduler could not overhear the inbox")]
pub struct InboxUnavailable(#[from] SendError<Overhear>);
