use std::time::Duration;

use kameo::error::SendError;

use crate::chat::{ChatUser, ChatUserId, WatchJoins};
use crate::game_monitor::League;
use crate::lichess;

mod chat_accounts;
mod commands;
mod config;
mod league;
mod linker;
mod linking;
mod links;
mod login;
pub mod metrics;
mod page;
mod page_link;
mod players;
mod players_of;
mod postgres;
mod progress;
mod rule_commands;
mod rules;

pub use chat_accounts::{ChatAccounts, Holder, LeagueSiteStatus, LeagueSiteUser};
pub use commands::{LinkCommand, LinkCommands};
pub use config::{Config, PublicUrl};
pub use league::{LeagueAccount, LeagueName, NamedLeague, OpenLeagues};
pub use linker::Linker;
pub use linking::{AccountsPage, Linking};
pub use links::{Choice, Holding, Link, LinkOutcome, Links, Row, Slot, UnlinkOutcome};
pub use login::Login;
pub use page::Pages;
pub use page_link::{PageLink, PageLinks, PageToken};
pub use players::{EmailMatch, Players};
pub use postgres::PostgresAccounts;
pub use progress::{LinkingProgress, LinkingStep};
pub use rule_commands::{RuleCommand, RuleCommands};
pub use rules::{LeagueRules, Rule, Rules, Sharing, Unlinking};

#[derive(Debug, thiserror::Error)]
#[error("accounts query failed")]
pub struct AccountsError(#[from] sqlx::Error);

pub trait Accounts: Clone + Send + Sync + 'static {
    fn links(
        &self,
        chat_user: ChatUserId,
    ) -> impl Future<Output = Result<Links, AccountsError>> + Send;

    fn link(
        &self,
        chat_user: ChatUserId,
        slot: &Slot,
        choice: &Choice,
        open: &[NamedLeague],
    ) -> impl Future<Output = Result<LinkOutcome, AccountsError>> + Send;

    fn unlink(
        &self,
        chat_user: ChatUserId,
        slot: &Slot,
        open: &[NamedLeague],
    ) -> impl Future<Output = Result<UnlinkOutcome, AccountsError>> + Send;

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

    fn shared_account_owners(
        &self,
    ) -> impl Future<Output = Result<Vec<ChatUserId>, AccountsError>> + Send;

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
