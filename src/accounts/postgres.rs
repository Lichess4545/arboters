use std::time::Duration;

use sha2::{Digest, Sha256};
use sqlx::{PgConnection, PgPool};

use crate::chat::{ChatUser, ChatUserId, FullName};
use crate::game_monitor::{League, league};
use crate::lichess;

use super::{
    Accounts, AccountsError, Choice, LeagueAccount, LeagueName, LeagueRules, LinkOutcome, Links,
    Login, NamedLeague, NewLink, OwnedAccount, PageToken, Rule, Rules, Sharing, Slot,
    UnlinkOutcome, Unlinking, sign_in,
};

#[derive(Clone, Debug)]
pub struct PostgresAccounts {
    pool: PgPool,
}

impl PostgresAccounts {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn stored_user_id(user_id: ChatUserId) -> Result<i64, sqlx::Error> {
    i64::try_from(user_id.0).map_err(|error| sqlx::Error::Encode(Box::new(error)))
}

fn stored_chat_user(user_id: i64) -> Result<ChatUserId, sqlx::Error> {
    Ok(ChatUserId(u64::try_from(user_id).map_err(undecodable)?))
}

fn stored_owner(user_id: i64, name: String) -> Result<ChatUser, sqlx::Error> {
    Ok(ChatUser {
        id: stored_chat_user(user_id)?,
        name: FullName::try_new(name).map_err(undecodable)?,
    })
}

fn stored_token(token: &PageToken) -> Vec<u8> {
    Sha256::digest(token.as_ref()).to_vec()
}

fn undecodable(error: impl std::error::Error + Send + Sync + 'static) -> sqlx::Error {
    sqlx::Error::Decode(Box::new(error))
}

fn stored_league(source: String, key: String) -> League {
    League {
        source: league::Source::new(source),
        key: league::Key::new(key),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "league_account_sharing", rename_all = "snake_case")]
enum StoredSharing {
    Shared,
    Separate,
}

impl From<Sharing> for StoredSharing {
    fn from(sharing: Sharing) -> Self {
        match sharing {
            Sharing::Shared => Self::Shared,
            Sharing::Separate => Self::Separate,
        }
    }
}

impl From<StoredSharing> for Sharing {
    fn from(sharing: StoredSharing) -> Self {
        match sharing {
            StoredSharing::Shared => Self::Shared,
            StoredSharing::Separate => Self::Separate,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "league_unlinking", rename_all = "snake_case")]
enum StoredUnlinking {
    Allowed,
    Forbidden,
}

impl From<Unlinking> for StoredUnlinking {
    fn from(unlinking: Unlinking) -> Self {
        match unlinking {
            Unlinking::Allowed => Self::Allowed,
            Unlinking::Forbidden => Self::Forbidden,
        }
    }
}

impl From<StoredUnlinking> for Unlinking {
    fn from(unlinking: StoredUnlinking) -> Self {
        match unlinking {
            StoredUnlinking::Allowed => Self::Allowed,
            StoredUnlinking::Forbidden => Self::Forbidden,
        }
    }
}

fn stored_rule(rule: Rule) -> (Option<StoredSharing>, Option<StoredUnlinking>) {
    match rule {
        Rule::Accounts(sharing) => (Some(sharing.into()), None),
        Rule::Unlinking(unlinking) => (None, Some(unlinking.into())),
    }
}

fn stored_rules(accounts: StoredSharing, unlinking: StoredUnlinking) -> Rules {
    Rules {
        accounts: accounts.into(),
        unlinking: unlinking.into(),
    }
}

#[derive(Debug, thiserror::Error)]
#[error("a stored login names only one of a league's source and key")]
struct HalfALeague;

fn stored_slot(source: Option<String>, key: Option<String>) -> Result<Slot, sqlx::Error> {
    match (source, key) {
        (None, None) => Ok(Slot::Shared),
        (Some(source), Some(key)) => Ok(Slot::Separate(stored_league(source, key))),
        _ => Err(undecodable(HalfALeague)),
    }
}

async fn locked_links_of(
    transaction: &mut PgConnection,
    chat_user: i64,
) -> Result<Links, sqlx::Error> {
    sqlx::query!("SELECT pg_advisory_xact_lock($1)", chat_user)
        .execute(&mut *transaction)
        .await?;
    links_of(transaction, chat_user).await
}

async fn links_of(connection: &mut PgConnection, chat_user: i64) -> Result<Links, sqlx::Error> {
    let shared = sqlx::query_scalar!(
        "SELECT lichess_user_id FROM shared_accounts WHERE chat_user_id = $1",
        chat_user,
    )
    .fetch_optional(&mut *connection)
    .await?;
    let separate = sqlx::query!(
        r#"
        SELECT league_source, league_key, league_name, lichess_user_id
        FROM league_accounts
        WHERE chat_user_id = $1
        "#,
        chat_user,
    )
    .fetch_all(&mut *connection)
    .await?;
    Ok(Links {
        shared: shared
            .map(|shared| lichess::UserId::try_new(shared).map_err(undecodable))
            .transpose()?,
        separate: separate
            .into_iter()
            .map(|row| {
                Ok((
                    stored_league(row.league_source, row.league_key),
                    LeagueAccount {
                        name: LeagueName::try_new(row.league_name).map_err(undecodable)?,
                        account: lichess::UserId::try_new(row.lichess_user_id)
                            .map_err(undecodable)?,
                    },
                ))
            })
            .collect::<Result<_, sqlx::Error>>()?,
    })
}

async fn rules_in(connection: &mut PgConnection) -> Result<LeagueRules, sqlx::Error> {
    let rows = sqlx::query!(
        r#"
        SELECT league_source, league_key,
            accounts AS "accounts: StoredSharing", unlinking AS "unlinking: StoredUnlinking"
        FROM league_account_rules
        "#
    )
    .fetch_all(connection)
    .await?;
    Ok(LeagueRules(
        rows.into_iter()
            .map(|row| {
                (
                    stored_league(row.league_source, row.league_key),
                    stored_rules(row.accounts, row.unlinking),
                )
            })
            .collect(),
    ))
}

async fn owner_after_claiming(
    transaction: &mut PgConnection,
    chat_user: i64,
    account: &lichess::UserId,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO lichess_account_owners (lichess_user_id, chat_user_id) VALUES ($1, $2)
        ON CONFLICT (lichess_user_id) DO UPDATE
            SET chat_user_id = lichess_account_owners.chat_user_id
        RETURNING chat_user_id
        "#,
        account.as_str(),
        chat_user,
    )
    .fetch_one(transaction)
    .await
}

async fn free_unlinked(transaction: &mut PgConnection, chat_user: i64) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"
        DELETE FROM lichess_account_owners AS owner
        WHERE owner.chat_user_id = $1
            AND NOT EXISTS (
                SELECT FROM shared_accounts WHERE lichess_user_id = owner.lichess_user_id
            )
            AND NOT EXISTS (
                SELECT FROM league_accounts WHERE lichess_user_id = owner.lichess_user_id
            )
        "#,
        chat_user,
    )
    .execute(transaction)
    .await?;
    Ok(())
}

async fn insert(
    transaction: &mut PgConnection,
    chat_user: i64,
    new: &NewLink,
) -> Result<(), sqlx::Error> {
    match new {
        NewLink::Shared(account) => sqlx::query!(
            "INSERT INTO shared_accounts (chat_user_id, lichess_user_id) VALUES ($1, $2)",
            chat_user,
            account.as_str(),
        ),
        NewLink::Separate(league, account) => sqlx::query!(
            r#"
            INSERT INTO league_accounts
                (chat_user_id, league_source, league_key, league_name, lichess_user_id)
            VALUES ($1, $2, $3, $4, $5)
            "#,
            chat_user,
            league.league.source.as_str(),
            league.league.key.as_str(),
            league.name.as_str(),
            account.as_str(),
        ),
    }
    .execute(transaction)
    .await?;
    Ok(())
}

async fn delete(
    transaction: &mut PgConnection,
    chat_user: i64,
    slot: &Slot,
) -> Result<(), sqlx::Error> {
    match slot {
        Slot::Shared => sqlx::query!(
            "DELETE FROM shared_accounts WHERE chat_user_id = $1",
            chat_user
        ),
        Slot::Separate(league) => sqlx::query!(
            r#"
            DELETE FROM league_accounts
            WHERE chat_user_id = $1 AND league_source = $2 AND league_key = $3
            "#,
            chat_user,
            league.source.as_str(),
            league.key.as_str(),
        ),
    }
    .execute(transaction)
    .await?;
    Ok(())
}

impl Accounts for PostgresAccounts {
    async fn links(&self, chat_user: ChatUserId) -> Result<Links, AccountsError> {
        let mut connection = self.pool.acquire().await?;
        Ok(links_of(&mut connection, stored_user_id(chat_user)?).await?)
    }

    async fn link(
        &self,
        chat_user: ChatUserId,
        slot: &Slot,
        choice: &Choice,
        open: &[NamedLeague],
    ) -> Result<LinkOutcome, AccountsError> {
        let chat_user = stored_user_id(chat_user)?;
        let mut transaction = self.pool.begin().await?;
        let links = locked_links_of(&mut transaction, chat_user).await?;
        let outcome = links.link(slot, choice, &rules_in(&mut transaction).await?, open);
        let LinkOutcome::Linked(new) = &outcome else {
            return Ok(outcome);
        };
        if owner_after_claiming(&mut transaction, chat_user, new.account()).await? != chat_user {
            return Ok(LinkOutcome::OwnedByAnother);
        }
        insert(&mut transaction, chat_user, new).await?;
        transaction.commit().await?;
        Ok(outcome)
    }

    async fn unlink(
        &self,
        chat_user: ChatUserId,
        slot: &Slot,
        open: &[NamedLeague],
    ) -> Result<UnlinkOutcome, AccountsError> {
        let chat_user = stored_user_id(chat_user)?;
        let mut transaction = self.pool.begin().await?;
        let links = locked_links_of(&mut transaction, chat_user).await?;
        let outcome = links.unlink(slot, &rules_in(&mut transaction).await?, open);
        if matches!(outcome, UnlinkOutcome::Unlinked { .. }) {
            delete(&mut transaction, chat_user, slot).await?;
            free_unlinked(&mut transaction, chat_user).await?;
        }
        transaction.commit().await?;
        Ok(outcome)
    }

    async fn open_page(
        &self,
        owner: &ChatUser,
        token: &PageToken,
        lifetime: Duration,
    ) -> Result<(), AccountsError> {
        sqlx::query!(
            r#"
            WITH expired AS (DELETE FROM account_pages WHERE expires_at <= now())
            INSERT INTO account_pages (token_sha256, chat_user_id, chat_user_name, expires_at)
            VALUES ($1, $2, $3, now() + $4)
            "#,
            stored_token(token),
            stored_user_id(owner.id)?,
            owner.name.as_str(),
            lifetime as Duration,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn page_owner(&self, token: &PageToken) -> Result<Option<ChatUser>, AccountsError> {
        let owner = sqlx::query!(
            r#"
            SELECT chat_user_id, chat_user_name FROM account_pages
            WHERE token_sha256 = $1 AND expires_at > now()
            "#,
            stored_token(token),
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(owner
            .map(|owner| stored_owner(owner.chat_user_id, owner.chat_user_name))
            .transpose()?)
    }

    async fn start_login(
        &self,
        state: &sign_in::State,
        login: &Login,
        lifetime: Duration,
    ) -> Result<(), AccountsError> {
        let league = match &login.slot {
            Slot::Shared => None,
            Slot::Separate(league) => Some(league),
        };
        sqlx::query!(
            r#"
            WITH expired AS (DELETE FROM lichess_logins WHERE expires_at <= now())
            INSERT INTO lichess_logins
                (state, chat_user_id, chat_user_name, league_source, league_key, code_verifier,
                expires_at)
            VALUES ($1, $2, $3, $4, $5, $6, now() + $7)
            "#,
            state.as_ref(),
            stored_user_id(login.chat_user.id)?,
            login.chat_user.name.as_str(),
            league.map(|league| league.source.as_str()),
            league.map(|league| league.key.as_str()),
            login.verifier.as_ref(),
            lifetime as Duration,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn take_login(&self, state: &sign_in::State) -> Result<Option<Login>, AccountsError> {
        let taken = sqlx::query!(
            r#"
            DELETE FROM lichess_logins WHERE state = $1
            RETURNING chat_user_id, chat_user_name, league_source, league_key, code_verifier,
                expires_at > now() AS "live!"
            "#,
            state.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(taken) = taken.filter(|taken| taken.live) else {
            return Ok(None);
        };
        Ok(Some(Login {
            chat_user: stored_owner(taken.chat_user_id, taken.chat_user_name)?,
            slot: stored_slot(taken.league_source, taken.league_key)?,
            verifier: sign_in::CodeVerifier::new(taken.code_verifier),
        }))
    }

    async fn owners(&self) -> Result<Vec<OwnedAccount>, AccountsError> {
        let owners = sqlx::query!(
            "SELECT lichess_user_id, chat_user_id FROM lichess_account_owners ORDER BY lichess_user_id"
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(owners
            .into_iter()
            .map(|owner| {
                Ok(OwnedAccount {
                    account: lichess::UserId::try_new(owner.lichess_user_id)
                        .map_err(undecodable)?,
                    owner: stored_chat_user(owner.chat_user_id)?,
                })
            })
            .collect::<Result<_, sqlx::Error>>()?)
    }

    async fn rules(&self) -> Result<LeagueRules, AccountsError> {
        Ok(rules_in(&mut *self.pool.acquire().await?).await?)
    }

    async fn set_rule(&self, league: &League, rule: Rule) -> Result<Rules, AccountsError> {
        let (accounts, unlinking) = stored_rule(rule);
        let set = sqlx::query!(
            r#"
            INSERT INTO league_account_rules (league_source, league_key, accounts, unlinking)
            VALUES ($1, $2, COALESCE($3, 'shared'::league_account_sharing),
                COALESCE($4, 'forbidden'::league_unlinking))
            ON CONFLICT (league_source, league_key) DO UPDATE SET
                accounts = COALESCE($3, league_account_rules.accounts),
                unlinking = COALESCE($4, league_account_rules.unlinking)
            RETURNING accounts AS "accounts: StoredSharing", unlinking AS "unlinking: StoredUnlinking"
            "#,
            league.source.as_str(),
            league.key.as_str(),
            accounts as Option<StoredSharing>,
            unlinking as Option<StoredUnlinking>,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(stored_rules(set.accounts, set.unlinking))
    }
}

#[cfg(test)]
mod tests;
