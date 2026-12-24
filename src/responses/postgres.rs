use sqlx::{PgConnection, PgPool};

use crate::chat::{ChannelId, ChannelTopic, MessageId, TopicName};

use super::model::{BotName, Dropped, Followed, NewResponse, Response, ResponseId, Source};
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

#[derive(Debug, thiserror::Error)]
#[error("a response has neither one message nor one topic as its source")]
struct NoSource;

struct StoredResponse {
    id: i64,
    phrase: String,
    matching: StoredMatching,
    source_message_id: Option<i64>,
    source_channel_id: Option<i64>,
    source_topic: Option<String>,
    bot_name: Option<String>,
}

fn channel_from(id: i64) -> Result<ChannelId, sqlx::Error> {
    u64::try_from(id).map(ChannelId).map_err(undecodable)
}

fn topic_from(channel: i64, name: String) -> Result<ChannelTopic, sqlx::Error> {
    Ok(ChannelTopic {
        channel: channel_from(channel)?,
        name: TopicName::try_new(name).map_err(undecodable)?,
    })
}

impl StoredResponse {
    fn source(&mut self) -> Result<Source, sqlx::Error> {
        match (
            self.source_message_id,
            self.source_channel_id,
            self.source_topic.take(),
        ) {
            (Some(message_id), None, None) => Ok(Source::Message(MessageId(
                u64::try_from(message_id).map_err(undecodable)?,
            ))),
            (None, Some(channel_id), Some(topic)) => {
                Ok(Source::Topic(topic_from(channel_id, topic)?))
            }
            _ => Err(undecodable(NoSource)),
        }
    }
}

impl TryFrom<StoredResponse> for Response {
    type Error = sqlx::Error;

    fn try_from(mut stored: StoredResponse) -> Result<Self, Self::Error> {
        Ok(Self {
            source: stored.source()?,
            bot: stored
                .bot_name
                .take()
                .map(|name| BotName::try_new(name).map_err(undecodable))
                .transpose()?,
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
        INSERT INTO responses (phrase, matching, source_message_id, bot_name, added_by_user_id)
        VALUES ($1, $2, $3, $4, $5)
        ON CONFLICT (lower(phrase), source_message_id)
        DO UPDATE SET
            phrase = EXCLUDED.phrase,
            matching = EXCLUDED.matching,
            bot_name = EXCLUDED.bot_name,
            added_by_user_id = EXCLUDED.added_by_user_id
        RETURNING id
        "#,
        response.phrase.as_str(),
        StoredMatching::from(response.matching) as StoredMatching,
        stored_id(message.0)?,
        response.bot.as_deref().map(String::as_str),
        stored_id(response.added_by.0)?,
    )
    .fetch_one(connection)
    .await
}

async fn add_topic(
    connection: &mut PgConnection,
    response: &NewResponse,
    topic: &ChannelTopic,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO responses
            (phrase, matching, source_channel_id, source_topic, bot_name, added_by_user_id)
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (lower(phrase), source_channel_id, lower(source_topic))
        DO UPDATE SET
            phrase = EXCLUDED.phrase,
            matching = EXCLUDED.matching,
            source_topic = EXCLUDED.source_topic,
            bot_name = EXCLUDED.bot_name,
            added_by_user_id = EXCLUDED.added_by_user_id
        RETURNING id
        "#,
        response.phrase.as_str(),
        StoredMatching::from(response.matching) as StoredMatching,
        stored_id(topic.channel.0)?,
        topic.name.as_str(),
        response.bot.as_deref().map(String::as_str),
        stored_id(response.added_by.0)?,
    )
    .fetch_one(connection)
    .await
}

async fn drop_duplicates(
    connection: &mut PgConnection,
    from: &ChannelTopic,
    to: &ChannelTopic,
) -> Result<Vec<Dropped>, sqlx::Error> {
    let dropped = sqlx::query!(
        r#"
        DELETE FROM responses AS here
        USING responses AS there
        WHERE here.source_channel_id = $1 AND lower(here.source_topic) = lower($2)
            AND there.source_channel_id = $3 AND lower(there.source_topic) = lower($4)
            AND lower(there.phrase) = lower(here.phrase)
            AND there.id <> here.id
        RETURNING here.id, there.id AS kept
        "#,
        stored_id(from.channel.0)?,
        from.name.as_str(),
        stored_id(to.channel.0)?,
        to.name.as_str(),
    )
    .fetch_all(connection)
    .await?;
    Ok(dropped
        .into_iter()
        .map(|row| Dropped {
            id: ResponseId(row.id),
            kept: ResponseId(row.kept),
        })
        .collect())
}

async fn move_sources(
    connection: &mut PgConnection,
    from: &ChannelTopic,
    to: &ChannelTopic,
) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        UPDATE responses SET source_channel_id = $3, source_topic = $4
        WHERE source_channel_id = $1 AND lower(source_topic) = lower($2)
        RETURNING id
        "#,
        stored_id(from.channel.0)?,
        from.name.as_str(),
        stored_id(to.channel.0)?,
        to.name.as_str(),
    )
    .fetch_all(connection)
    .await
}

async fn select(
    connection: &mut PgConnection,
    phrase: Option<&Phrase>,
    ids: Option<&[i64]>,
) -> Result<Vec<Response>, ResponsesError> {
    let stored = sqlx::query_as!(
        StoredResponse,
        r#"
        SELECT id, phrase, matching AS "matching: StoredMatching",
            source_message_id, source_channel_id, source_topic, bot_name
        FROM responses
        WHERE ($1::TEXT IS NULL OR lower(phrase) = lower($1))
            AND ($2::BIGINT[] IS NULL OR id = ANY($2))
        ORDER BY lower(phrase), id
        "#,
        phrase.map(|phrase| phrase.as_str()),
        ids,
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
            Source::Topic(topic) => add_topic(&mut connection, &response, topic).await?,
        };
        Ok(ResponseId(id))
    }

    async fn list(&self, phrase: Option<&Phrase>) -> Result<Vec<Response>, ResponsesError> {
        select(&mut *self.pool.acquire().await?, phrase, None).await
    }

    async fn remove(&self, id: ResponseId) -> Result<bool, ResponsesError> {
        let deleted = sqlx::query!("DELETE FROM responses WHERE id = $1", id.0)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected() > 0)
    }

    async fn follow(
        &self,
        from: &ChannelTopic,
        to: &ChannelTopic,
    ) -> Result<Followed, ResponsesError> {
        let mut transaction = self.pool.begin().await?;
        let dropped = drop_duplicates(&mut transaction, from, to).await?;
        let moved = move_sources(&mut transaction, from, to).await?;
        let moved = select(&mut transaction, None, Some(&moved)).await?;
        transaction.commit().await?;
        Ok(Followed { moved, dropped })
    }
}

#[cfg(test)]
mod tests;
