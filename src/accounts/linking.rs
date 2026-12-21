use std::collections::BTreeMap;

use crate::chat::ChatUserId;
use crate::lichess;
use crate::telemetry::cause_of;

use super::{
    Accounts, AccountsError, ChatAccounts, Choice, Holder, LeagueSiteStatus, LinkOutcome,
    NamedLeague, Row, Slot, UnlinkOutcome, metrics,
};

#[derive(Clone, Debug)]
pub struct Linking<A, C> {
    accounts: A,
    chat_accounts: C,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountsPage {
    pub rows: Vec<Row>,
    pub league_site: BTreeMap<lichess::UserId, LeagueSiteStatus>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Claim {
    AlreadyTheirs,
    JustMade,
}

impl<A: Accounts, C: ChatAccounts> Linking<A, C> {
    #[must_use]
    pub const fn new(accounts: A, chat_accounts: C) -> Self {
        Self {
            accounts,
            chat_accounts,
        }
    }

    pub async fn page(
        &self,
        chat_user: ChatUserId,
        open: &[NamedLeague],
    ) -> Result<AccountsPage, AccountsError> {
        let links = self.accounts.links(chat_user).await?;
        let mut league_site = BTreeMap::new();
        for account in links.accounts() {
            let status = self.fill(&account, chat_user).await;
            league_site.insert(account, status);
        }
        Ok(AccountsPage {
            rows: links.rows(&self.accounts.rules().await?, open),
            league_site,
        })
    }

    pub async fn fill_league_site(&self) {
        let owners = match self.accounts.owners().await {
            Ok(owners) => owners,
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), "could not read the linked accounts to fill on the league site");
                return;
            }
        };
        for owned in owners {
            self.fill(&owned.account, owned.owner).await;
        }
    }

    pub async fn link(
        &self,
        chat_user: ChatUserId,
        slot: &Slot,
        choice: &Choice,
        open: &[NamedLeague],
    ) -> Result<LinkOutcome, AccountsError> {
        let outcome = self.try_link(chat_user, slot, choice, open).await;
        metrics::link_asked(&outcome);
        outcome
    }

    async fn try_link(
        &self,
        chat_user: ChatUserId,
        slot: &Slot,
        choice: &Choice,
        open: &[NamedLeague],
    ) -> Result<LinkOutcome, AccountsError> {
        let links = self.accounts.links(chat_user).await?;
        let allowed = links.link(slot, choice, &self.accounts.rules().await?, open);
        let LinkOutcome::Linked(new) = &allowed else {
            return Ok(allowed);
        };
        let claim = match self.claim(new.account(), chat_user).await {
            Ok(claim) => claim,
            Err(refused) => return Ok(refused),
        };
        let recorded = self.accounts.link(chat_user, slot, choice, open).await;
        if let Ok(LinkOutcome::Linked(new)) = &recorded {
            log_linked(chat_user, slot, new.account());
        }
        if claim == Claim::JustMade && !matches!(recorded, Ok(LinkOutcome::Linked(_))) {
            self.release(new.account(), chat_user).await;
        }
        recorded
    }

    pub async fn unlink(
        &self,
        chat_user: ChatUserId,
        slot: &Slot,
        open: &[NamedLeague],
    ) -> Result<UnlinkOutcome, AccountsError> {
        let outcome = self.accounts.unlink(chat_user, slot, open).await;
        metrics::unlink_asked(&outcome);
        let outcome = outcome?;
        if matches!(outcome, UnlinkOutcome::Unlinked { .. }) {
            log_unlinked(chat_user, slot);
        }
        if let UnlinkOutcome::Unlinked {
            freed: Some(account),
        } = &outcome
        {
            self.release(account, chat_user).await;
        }
        Ok(outcome)
    }

    async fn fill(&self, account: &lichess::UserId, owner: ChatUserId) -> LeagueSiteStatus {
        let held = match self.chat_accounts.holder(account, owner).await {
            Ok(Holder::Nobody) => self.chat_accounts.claim(account, owner).await,
            held => held,
        };
        let status = match held {
            Ok(Holder::ThisChatUser) => LeagueSiteStatus::Linked,
            Ok(Holder::AnotherChatUser(holder)) => {
                tracing::info!(chat_user_id = owner.0, lichess_user = %account, league_site_user = %holder, "the league site links a linked Lichess account to someone else");
                LeagueSiteStatus::HeldByAnother
            }
            Ok(Holder::OldSlackAccount(holder)) => {
                tracing::info!(chat_user_id = owner.0, lichess_user = %account, league_site_user = %holder, "the league site still links a linked Lichess account to an old Slack account");
                LeagueSiteStatus::OldSlackAccount
            }
            Ok(Holder::Nobody) => LeagueSiteStatus::Unchecked,
            Err(error) => {
                tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = owner.0, lichess_user = %account, "could not check whom the league site links a Lichess account to");
                LeagueSiteStatus::Unchecked
            }
        };
        metrics::league_site_checked(status);
        status
    }

    async fn claim(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<Claim, LinkOutcome> {
        let held = match self.chat_accounts.holder(account, chat_user).await {
            Ok(Holder::Nobody) => self
                .chat_accounts
                .claim(account, chat_user)
                .await
                .map(|holder| (holder, Claim::JustMade)),
            Ok(holder) => Ok((holder, Claim::AlreadyTheirs)),
            Err(error) => Err(error),
        };
        match held {
            Ok((Holder::ThisChatUser, claim)) => Ok(claim),
            Ok((Holder::AnotherChatUser(_), _)) => {
                Err(LinkOutcome::OwnedByAnotherOnLeagueSite(account.clone()))
            }
            Ok((Holder::OldSlackAccount(_), _)) => {
                Err(LinkOutcome::OldSlackAccountOnLeagueSite(account.clone()))
            }
            Ok((Holder::Nobody, _)) => Err(LinkOutcome::LeagueSiteUnavailable),
            Err(error) => {
                tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = chat_user.0, lichess_user = %account, "could not link a Lichess account on the league site");
                Err(LinkOutcome::LeagueSiteUnavailable)
            }
        }
    }

    async fn release(&self, account: &lichess::UserId, chat_user: ChatUserId) {
        if let Err(error) = self.chat_accounts.release(account, chat_user).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = chat_user.0, lichess_user = %account, "could not unlink a Lichess account on the league site");
        }
    }
}

fn log_linked(chat_user: ChatUserId, slot: &Slot, account: &lichess::UserId) {
    let league = slot.league();
    tracing::info!(
        chat_user_id = chat_user.0,
        lichess_user = %account,
        league_source = league.map(|league| display(&league.source)),
        league_key = league.map(|league| display(&league.key)),
        "Lichess account linked"
    );
}

fn log_unlinked(chat_user: ChatUserId, slot: &Slot) {
    let league = slot.league();
    tracing::info!(
        chat_user_id = chat_user.0,
        league_source = league.map(|league| display(&league.source)),
        league_key = league.map(|league| display(&league.key)),
        "Lichess account unlinked"
    );
}

#[cfg(test)]
mod tests;
