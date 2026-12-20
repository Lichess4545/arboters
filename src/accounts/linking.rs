use std::collections::BTreeSet;

use crate::chat::ChatUserId;
use crate::lichess;

use super::{
    Accounts, AccountsError, ChatAccounts, Choice, LinkOutcome, Links, NamedLeague, Row, Slot,
    UnlinkOutcome,
};

#[derive(Clone, Debug)]
pub struct Linking<A, C> {
    accounts: A,
    chat_accounts: C,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountsPage {
    pub rows: Vec<Row>,
    pub held_by_others: BTreeSet<lichess::UserId>,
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
        Ok(AccountsPage {
            rows: links.rows(&self.accounts.rules().await?, open),
            held_by_others: self.held_by_others(chat_user, &links).await,
        })
    }

    pub async fn link(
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
        let outcome = self.accounts.unlink(chat_user, slot, open).await?;
        if let UnlinkOutcome::Unlinked {
            freed: Some(account),
        } = &outcome
        {
            self.release(account, chat_user).await;
        }
        Ok(outcome)
    }

    async fn held_by_others(
        &self,
        chat_user: ChatUserId,
        links: &Links,
    ) -> BTreeSet<lichess::UserId> {
        let mut held = BTreeSet::new();
        for account in links.accounts() {
            match self.chat_accounts.holder(&account).await {
                Ok(Some(holder)) if holder != chat_user => {
                    held.insert(account);
                }
                Ok(_) => {}
                Err(error) => {
                    tracing::warn!(error = %error, cause = ?std::error::Error::source(&error), user = chat_user.0, lichess = %account, "could not read whom the league site links a Lichess account to");
                }
            }
        }
        held
    }

    async fn claim(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<Claim, LinkOutcome> {
        let held = match self.chat_accounts.holder(account).await {
            Ok(None) => self
                .chat_accounts
                .claim(account, chat_user)
                .await
                .map(|holder| (holder, Claim::JustMade)),
            Ok(Some(holder)) => Ok((holder, Claim::AlreadyTheirs)),
            Err(error) => Err(error),
        };
        match held {
            Ok((holder, claim)) if holder == chat_user => Ok(claim),
            Ok(_) => Err(LinkOutcome::OwnedByAnotherOnLeagueSite(account.clone())),
            Err(error) => {
                tracing::warn!(error = %error, cause = ?std::error::Error::source(&error), user = chat_user.0, lichess = %account, "could not link a Lichess account on the league site");
                Err(LinkOutcome::LeagueSiteUnavailable)
            }
        }
    }

    async fn release(&self, account: &lichess::UserId, chat_user: ChatUserId) {
        if let Err(error) = self.chat_accounts.release(account, chat_user).await {
            tracing::warn!(error = %error, cause = ?std::error::Error::source(&error), user = chat_user.0, lichess = %account, "could not unlink a Lichess account on the league site");
        }
    }
}

#[cfg(test)]
mod tests;
