use std::collections::BTreeMap;

use kameo::error::SendError;

use crate::chat::{ChatUserId, WatchJoins};
use crate::game_monitor::League;
use crate::lichess;

mod league;
mod linker;
mod players;
mod postgres;

pub use league::{LeagueAccount, LeagueName, NamedLeague, OpenLeagues};
pub use linker::Linker;
pub use players::{EmailMatch, Players};
pub use postgres::PostgresAccounts;

#[derive(Debug, thiserror::Error)]
#[error("accounts query failed")]
pub struct AccountsError(#[from] sqlx::Error);

pub trait Accounts: Clone + Send + Sync + 'static {
    fn fill(
        &self,
        chat_user: ChatUserId,
        leagues: &[NamedLeague],
        lichess_user: &lichess::UserId,
    ) -> impl Future<Output = Result<u64, AccountsError>> + Send;

    fn linked(
        &self,
        chat_user: ChatUserId,
    ) -> impl Future<Output = Result<BTreeMap<League, LeagueAccount>, AccountsError>> + Send;
}

#[derive(Debug, thiserror::Error)]
#[error("the linker could not watch the inbox for users who join")]
pub struct InboxUnavailable(#[from] SendError<WatchJoins>);
