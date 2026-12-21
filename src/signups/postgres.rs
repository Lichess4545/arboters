use sqlx::PgPool;

use crate::chat::{ChatUserId, MessageId};

use super::{Linking, SignUp, SignUps, SignUpsError};

#[derive(Clone, Debug)]
pub struct PostgresSignUps {
    pool: PgPool,
}

impl PostgresSignUps {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "sign_up_linking", rename_all = "snake_case")]
enum StoredLinking {
    Automatic,
    Waiting,
    ByHand,
}

impl From<Linking> for StoredLinking {
    fn from(linking: Linking) -> Self {
        match linking {
            Linking::Automatic => Self::Automatic,
            Linking::Waiting => Self::Waiting,
            Linking::ByHand => Self::ByHand,
        }
    }
}

impl From<StoredLinking> for Linking {
    fn from(linking: StoredLinking) -> Self {
        match linking {
            StoredLinking::Automatic => Self::Automatic,
            StoredLinking::Waiting => Self::Waiting,
            StoredLinking::ByHand => Self::ByHand,
        }
    }
}

fn stored_id(id: u64) -> Result<i64, sqlx::Error> {
    i64::try_from(id).map_err(|error| sqlx::Error::Encode(Box::new(error)))
}

fn read_id(id: i64) -> Result<u64, sqlx::Error> {
    u64::try_from(id).map_err(|error| sqlx::Error::Decode(Box::new(error)))
}

impl SignUps for PostgresSignUps {
    async fn sign_up(&self, user: ChatUserId) -> Result<SignUp, SignUpsError> {
        let row = sqlx::query!(
            r#"
            SELECT announcement_message_id, linking AS "linking: StoredLinking"
            FROM sign_ups
            WHERE chat_user_id = $1
            "#,
            stored_id(user.0)?,
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(SignUp::default());
        };
        Ok(SignUp {
            announcement: row
                .announcement_message_id
                .map(read_id)
                .transpose()?
                .map(MessageId),
            linking: row.linking.map(Linking::from),
        })
    }

    async fn save(&self, user: ChatUserId, sign_up: SignUp) -> Result<(), SignUpsError> {
        sqlx::query!(
            r#"
            INSERT INTO sign_ups (chat_user_id, announcement_message_id, linking)
            VALUES ($1, $2, $3)
            ON CONFLICT (chat_user_id)
            DO UPDATE SET
                announcement_message_id = EXCLUDED.announcement_message_id,
                linking = EXCLUDED.linking
            "#,
            stored_id(user.0)?,
            sign_up
                .announcement
                .map(|announcement| stored_id(announcement.0))
                .transpose()?,
            sign_up.linking.map(StoredLinking::from) as Option<StoredLinking>,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
