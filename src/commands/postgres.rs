use std::time::Duration;

use sqlx::PgPool;
use sqlx::types::Json;

use crate::chat::{ChatUserId, MessageId};

use super::{Confirm, Confirmations, ConfirmationsError, Proposal, Replied};

#[derive(Clone, Debug)]
pub struct PostgresConfirmations {
    pool: PgPool,
}

impl PostgresConfirmations {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

fn stored_message_id(id: MessageId) -> Result<i64, sqlx::Error> {
    stored(id.0)
}

fn stored_user_id(id: ChatUserId) -> Result<i64, sqlx::Error> {
    stored(id.0)
}

fn stored(id: u64) -> Result<i64, sqlx::Error> {
    i64::try_from(id).map_err(|error| sqlx::Error::Encode(Box::new(error)))
}

impl Confirmations for PostgresConfirmations {
    async fn propose(
        &self,
        replied: &Replied,
        lifetime: Duration,
    ) -> Result<(), ConfirmationsError> {
        sqlx::query!(
            r#"
            WITH expired AS (
                DELETE FROM pending_confirmations WHERE expires_at <= now() AND message_id <> $1
            )
            INSERT INTO pending_confirmations (message_id, chat_user_id, proposals, expires_at)
            VALUES ($1, $2, $3, now() + $4)
            ON CONFLICT (message_id) DO UPDATE SET
                chat_user_id = EXCLUDED.chat_user_id,
                proposals = EXCLUDED.proposals,
                expires_at = EXCLUDED.expires_at
            "#,
            stored_message_id(replied.reply)?,
            stored_user_id(replied.confirmer)?,
            Json(&replied.proposals) as _,
            lifetime as Duration,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn withdraw(&self, reply: MessageId) -> Result<(), ConfirmationsError> {
        sqlx::query!(
            "DELETE FROM pending_confirmations WHERE message_id = $1",
            stored_message_id(reply)?,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    async fn take(&self, confirm: Confirm) -> Result<Option<Vec<Proposal>>, ConfirmationsError> {
        let taken = sqlx::query!(
            r#"
            DELETE FROM pending_confirmations WHERE message_id = $1 AND chat_user_id = $2
            RETURNING proposals AS "proposals: Json<Vec<Proposal>>", expires_at > now() AS "live!"
            "#,
            stored_message_id(confirm.reply)?,
            stored_user_id(confirm.confirmer)?,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(taken
            .filter(|taken| taken.live)
            .map(|taken| taken.proposals.0))
    }
}

#[cfg(test)]
mod tests;
