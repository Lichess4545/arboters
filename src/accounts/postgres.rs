use std::collections::BTreeMap;
use std::time::Duration;

use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::chat::{ChatUser, ChatUserId, FullName};
use crate::game_monitor::{League, league};
use crate::lichess;

use super::{
    Accounts, AccountsError, LeagueAccount, LeagueName, LeagueRules, Login, NamedLeague, PageToken,
    Rule, Rules, Sharing, Unlinking,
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

impl Accounts for PostgresAccounts {
    async fn fill(
        &self,
        chat_user: ChatUserId,
        leagues: &[NamedLeague],
        lichess_user: &lichess::UserId,
    ) -> Result<u64, AccountsError> {
        let sources: Vec<String> = leagues
            .iter()
            .map(|named| named.league.source.to_string())
            .collect();
        let keys: Vec<String> = leagues
            .iter()
            .map(|named| named.league.key.to_string())
            .collect();
        let names: Vec<String> = leagues.iter().map(|named| named.name.to_string()).collect();
        let chat_user = stored_user_id(chat_user)?;
        let mut transaction = self.pool.begin().await?;
        sqlx::query!("SELECT pg_advisory_xact_lock($1)", chat_user)
            .execute(&mut *transaction)
            .await?;
        let filled = sqlx::query!(
            r#"
            WITH shared AS (
                SELECT linked.lichess_user_id
                FROM league_accounts AS linked
                LEFT JOIN league_account_rules AS rules
                    ON rules.league_source = linked.league_source
                    AND rules.league_key = linked.league_key
                WHERE linked.chat_user_id = $1
                    AND COALESCE(rules.accounts, 'shared') = 'shared'
            )
            INSERT INTO league_accounts (chat_user_id, league_source, league_key, league_name, lichess_user_id)
            SELECT $1, league.source, league.key, league.name, $5
            FROM UNNEST($2::TEXT[], $3::TEXT[], $4::TEXT[]) AS league (source, key, name)
            LEFT JOIN league_account_rules AS rules
                ON rules.league_source = league.source AND rules.league_key = league.key
            WHERE rules.accounts = 'separate'
                OR NOT EXISTS (SELECT FROM shared)
                OR $5 IN (SELECT lichess_user_id FROM shared)
            ON CONFLICT (chat_user_id, league_source, league_key) DO NOTHING
            "#,
            chat_user,
            &sources,
            &keys,
            &names,
            lichess_user.as_str(),
        )
        .execute(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(filled.rows_affected())
    }

    async fn linked(
        &self,
        chat_user: ChatUserId,
    ) -> Result<BTreeMap<League, LeagueAccount>, AccountsError> {
        let rows = sqlx::query!(
            r#"
            SELECT league_source, league_key, league_name, lichess_user_id
            FROM league_accounts
            WHERE chat_user_id = $1
            "#,
            stored_user_id(chat_user)?,
        )
        .fetch_all(&self.pool)
        .await?;
        let linked = rows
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
            .collect::<Result<_, sqlx::Error>>()?;
        Ok(linked)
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
        state: &lichess::State,
        login: &Login,
        lifetime: Duration,
    ) -> Result<(), AccountsError> {
        let league = &login.league;
        sqlx::query!(
            r#"
            WITH expired AS (DELETE FROM lichess_logins WHERE expires_at <= now())
            INSERT INTO lichess_logins
                (state, chat_user_id, chat_user_name, league_source, league_key, league_name,
                code_verifier, expires_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7, now() + $8)
            "#,
            state.as_ref(),
            stored_user_id(login.chat_user.id)?,
            login.chat_user.name.as_str(),
            league.league.source.as_str(),
            league.league.key.as_str(),
            league.name.as_str(),
            login.verifier.as_ref(),
            lifetime as Duration,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn take_login(&self, state: &lichess::State) -> Result<Option<Login>, AccountsError> {
        let taken = sqlx::query!(
            r#"
            DELETE FROM lichess_logins WHERE state = $1
            RETURNING chat_user_id, chat_user_name, league_source, league_key, league_name,
                code_verifier, expires_at > now() AS "live!"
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
            league: NamedLeague {
                league: stored_league(taken.league_source, taken.league_key),
                name: LeagueName::try_new(taken.league_name).map_err(undecodable)?,
            },
            verifier: lichess::CodeVerifier::new(taken.code_verifier),
        }))
    }

    async fn unlink(
        &self,
        chat_user: ChatUserId,
        league: &League,
    ) -> Result<Unlinking, AccountsError> {
        let unlinking = sqlx::query_scalar!(
            r#"
            WITH rule AS (
                SELECT COALESCE(
                    (SELECT unlinking FROM league_account_rules
                    WHERE league_source = $2 AND league_key = $3),
                    'forbidden'
                ) AS unlinking
            ),
            unlinked AS (
                DELETE FROM league_accounts
                WHERE chat_user_id = $1 AND league_source = $2 AND league_key = $3
                    AND (SELECT unlinking FROM rule) = 'allowed'
            )
            SELECT unlinking AS "unlinking!: StoredUnlinking" FROM rule
            "#,
            stored_user_id(chat_user)?,
            league.source.as_str(),
            league.key.as_str(),
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(unlinking.into())
    }

    async fn rules(&self) -> Result<LeagueRules, AccountsError> {
        let rows = sqlx::query!(
            r#"
            SELECT league_source, league_key,
                accounts AS "accounts: StoredSharing", unlinking AS "unlinking: StoredUnlinking"
            FROM league_account_rules
            "#
        )
        .fetch_all(&self.pool)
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
