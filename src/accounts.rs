use std::collections::BTreeMap;
use std::time::Duration;

use kameo::error::SendError;

use crate::chat::{ChatUser, ChatUserId, WatchJoins};
use crate::game_monitor::League;
use crate::lichess;

mod commands;
mod config;
mod league;
mod linker;
mod login;
mod page;
mod page_link;
mod players;
mod postgres;
mod rule_commands;
mod rules;

pub use commands::{LinkCommand, LinkCommands};
pub use config::{Config, PublicUrl};
pub use league::{LeagueAccount, LeagueName, NamedLeague, OpenLeagues};
pub use linker::Linker;
pub use login::Login;
pub use page::Pages;
pub use page_link::{PageLink, PageLinks, PageToken};
pub use players::{EmailMatch, Players};
pub use postgres::PostgresAccounts;
pub use rule_commands::{RuleCommand, RuleCommands};
pub use rules::{LeagueRules, Rule, Rules, Sharing, Unlinking};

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

    fn open_page(
        &self,
        owner: &ChatUser,
        token: &PageToken,
        lifetime: Duration,
    ) -> impl Future<Output = Result<(), AccountsError>> + Send;

    fn page_owner(
        &self,
        token: &PageToken,
    ) -> impl Future<Output = Result<Option<ChatUser>, AccountsError>> + Send;

    fn start_login(
        &self,
        state: &lichess::State,
        login: &Login,
        lifetime: Duration,
    ) -> impl Future<Output = Result<(), AccountsError>> + Send;

    fn take_login(
        &self,
        state: &lichess::State,
    ) -> impl Future<Output = Result<Option<Login>, AccountsError>> + Send;

    fn unlink(
        &self,
        chat_user: ChatUserId,
        league: &League,
    ) -> impl Future<Output = Result<Unlinking, AccountsError>> + Send;

    fn rules(&self) -> impl Future<Output = Result<LeagueRules, AccountsError>> + Send;

    fn set_rule(
        &self,
        league: &League,
        rule: Rule,
    ) -> impl Future<Output = Result<Rules, AccountsError>> + Send;
}

#[derive(Debug, thiserror::Error)]
#[error("the linker could not watch the inbox for users who join")]
pub struct InboxUnavailable(#[from] SendError<WatchJoins>);
