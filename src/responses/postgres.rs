use sqlx::{PgConnection, PgPool};

use crate::chat::MessageId;

use super::model::{NewResponse, Response, ResponseId, Source};
use super::phrase::{Matching, Phrase};
use super::{Responses, ResponsesError};

#[derive(Clone, Debug)]
pub struct PostgresResponses {
    pool: PgPool,
}

impl PostgresResponses {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "response_matching", rename_all = "snake_case")]
enum StoredMatching {
    AnyCase,
    ExactCase,
}

impl From<Matching> for StoredMatching {
    fn from(matching: Matching) -> Self {
        match matching {
            Matching::AnyCase => Self::AnyCase,
            Matching::ExactCase => Self::ExactCase,
        }
    }
}

impl From<StoredMatching> for Matching {
    fn from(matching: StoredMatching) -> Self {
        match matching {
            StoredMatching::AnyCase => Self::AnyCase,
            StoredMatching::ExactCase => Self::ExactCase,
        }
    }
}

fn stored_id(id: u64) -> Result<i64, sqlx::Error> {
    i64::try_from(id).map_err(|error| sqlx::Error::Encode(Box::new(error)))
}

fn undecodable(error: impl std::error::Error + Send + Sync + 'static) -> sqlx::Error {
    sqlx::Error::Decode(Box::new(error))
}

struct StoredResponse {
    id: i64,
    phrase: String,
    matching: StoredMatching,
    source_message_id: i64,
}

impl StoredResponse {
    fn source(&self) -> Result<Source, sqlx::Error> {
        Ok(Source::Message(MessageId(
            u64::try_from(self.source_message_id).map_err(undecodable)?,
        )))
    }
}

impl TryFrom<StoredResponse> for Response {
    type Error = sqlx::Error;

    fn try_from(stored: StoredResponse) -> Result<Self, Self::Error> {
        Ok(Self {
            source: stored.source()?,
            id: ResponseId(stored.id),
            phrase: Phrase::try_new(stored.phrase).map_err(undecodable)?,
            matching: stored.matching.into(),
        })
    }
}

async fn add_message(
    connection: &mut PgConnection,
    response: &NewResponse,
    message: MessageId,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO responses (phrase, matching, source_message_id, added_by_user_id)
        VALUES ($1, $2, $3, $4)
        ON CONFLICT (lower(phrase), source_message_id)
        DO UPDATE SET
            phrase = EXCLUDED.phrase,
            matching = EXCLUDED.matching,
            added_by_user_id = EXCLUDED.added_by_user_id
        RETURNING id
        "#,
        response.phrase.as_str(),
        StoredMatching::from(response.matching) as StoredMatching,
        stored_id(message.0)?,
        stored_id(response.added_by.0)?,
    )
    .fetch_one(connection)
    .await
}

async fn select(
    connection: &mut PgConnection,
    phrase: Option<&Phrase>,
) -> Result<Vec<Response>, ResponsesError> {
    let stored = sqlx::query_as!(
        StoredResponse,
        r#"
        SELECT id, phrase, matching AS "matching: StoredMatching",
            source_message_id
        FROM responses
        WHERE $1::TEXT IS NULL OR lower(phrase) = lower($1)
        ORDER BY lower(phrase), id
        "#,
        phrase.map(|phrase| phrase.as_str()),
    )
    .fetch_all(connection)
    .await?;
    Ok(stored
        .into_iter()
        .map(Response::try_from)
        .collect::<Result<_, _>>()?)
}

impl Responses for PostgresResponses {
    async fn add(&self, response: NewResponse) -> Result<ResponseId, ResponsesError> {
        let mut connection = self.pool.acquire().await?;
        let id = match &response.source {
            Source::Message(message) => add_message(&mut connection, &response, *message).await?,
        };
        Ok(ResponseId(id))
    }

    async fn list(&self, phrase: Option<&Phrase>) -> Result<Vec<Response>, ResponsesError> {
        select(&mut *self.pool.acquire().await?, phrase).await
    }

    async fn remove(&self, id: ResponseId) -> Result<bool, ResponsesError> {
        let deleted = sqlx::query!("DELETE FROM responses WHERE id = $1", id.0)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected() > 0)
    }
}

#[cfg(test)]
mod tests;
