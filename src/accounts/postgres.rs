use std::collections::BTreeMap;
use std::time::Duration;

use sha2::{Digest, Sha256};
use sqlx::PgPool;

use crate::chat::{ChatUser, ChatUserId, FullName};
use crate::game_monitor::{League, league};
use crate::lichess;

use super::{Accounts, AccountsError, LeagueAccount, LeagueName, Login, NamedLeague, PageToken};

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
        let filled = sqlx::query!(
            r#"
            INSERT INTO league_accounts (chat_user_id, league_source, league_key, league_name, lichess_user_id)
            SELECT $1, league.source, league.key, league.name, $5
            FROM UNNEST($2::TEXT[], $3::TEXT[], $4::TEXT[]) AS league (source, key, name)
            ON CONFLICT (chat_user_id, league_source, league_key) DO NOTHING
            "#,
            stored_user_id(chat_user)?,
            &sources,
            &keys,
            &names,
            lichess_user.as_str(),
        )
        .execute(&self.pool)
        .await?;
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

    async fn unlink(&self, chat_user: ChatUserId, league: &League) -> Result<(), AccountsError> {
        sqlx::query!(
            r#"
            DELETE FROM league_accounts
            WHERE chat_user_id = $1 AND league_source = $2 AND league_key = $3
            "#,
            stored_user_id(chat_user)?,
            league.source.as_str(),
            league.key.as_str(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
