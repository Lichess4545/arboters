use sqlx::{PgConnection, PgPool};

use crate::chat::{ChannelId, ChannelTopic, MessageId, TopicName};

use super::model::{BotName, Dropped, Followed, NewResponse, Place, Response, ResponseId, Source};
use super::phrase::{Extent, Matching, Phrase};
use super::tag::Tagging;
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

const fn is_whole_message(extent: Extent) -> bool {
    matches!(extent, Extent::WholeMessage)
}

const fn extent_from(whole_message: bool) -> Extent {
    if whole_message {
        Extent::WholeMessage
    } else {
        Extent::Anywhere
    }
}

const fn is_when_tagged(tagging: Tagging) -> bool {
    matches!(tagging, Tagging::Required)
}

const fn tagging_from(when_tagged: bool) -> Tagging {
    if when_tagged {
        Tagging::Required
    } else {
        Tagging::Optional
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
    whole_message: bool,
    when_tagged: bool,
    source_message_id: Option<i64>,
    source_channel_id: Option<i64>,
    source_topic: Option<String>,
    bot_name: Option<String>,
    place_channels: Vec<i64>,
    place_topics: Vec<Option<String>>,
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

    fn places(&mut self) -> Result<Vec<Place>, sqlx::Error> {
        let topics = std::mem::take(&mut self.place_topics);
        self.place_channels
            .iter()
            .zip(topics)
            .map(|(&channel, topic)| match topic {
                Some(topic) => Ok(Place::Topic(topic_from(channel, topic)?)),
                None => Ok(Place::Channel(channel_from(channel)?)),
            })
            .collect()
    }
}

impl TryFrom<StoredResponse> for Response {
    type Error = sqlx::Error;

    fn try_from(mut stored: StoredResponse) -> Result<Self, Self::Error> {
        Ok(Self {
            source: stored.source()?,
            places: stored.places()?,
            bot: stored
                .bot_name
                .take()
                .map(|name| BotName::try_new(name).map_err(undecodable))
                .transpose()?,
            id: ResponseId(stored.id),
            phrase: Phrase::try_new(stored.phrase).map_err(undecodable)?,
            matching: stored.matching.into(),
            extent: extent_from(stored.whole_message),
            tagging: tagging_from(stored.when_tagged),
        })
    }
}

fn stored_places(places: &[Place]) -> Result<(Vec<i64>, Vec<Option<String>>), sqlx::Error> {
    places
        .iter()
        .map(|place| match place {
            Place::Channel(channel) => Ok((stored_id(channel.0)?, None)),
            Place::Topic(topic) => Ok((stored_id(topic.channel.0)?, Some(topic.name.to_string()))),
        })
        .collect()
}

async fn add_message(
    connection: &mut PgConnection,
    response: &NewResponse,
    message: MessageId,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO responses (
            phrase, matching, whole_message, when_tagged, source_message_id, bot_name,
            added_by_user_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        ON CONFLICT (lower(phrase), source_message_id)
        DO UPDATE SET
            phrase = EXCLUDED.phrase,
            matching = EXCLUDED.matching,
            whole_message = EXCLUDED.whole_message,
            when_tagged = EXCLUDED.when_tagged,
            bot_name = EXCLUDED.bot_name,
            added_by_user_id = EXCLUDED.added_by_user_id
        RETURNING id
        "#,
        response.phrase.as_str(),
        StoredMatching::from(response.matching) as StoredMatching,
        is_whole_message(response.extent),
        is_when_tagged(response.tagging),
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
        INSERT INTO responses (
            phrase, matching, whole_message, when_tagged, source_channel_id, source_topic,
            bot_name, added_by_user_id
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        ON CONFLICT (lower(phrase), source_channel_id, lower(source_topic))
        DO UPDATE SET
            phrase = EXCLUDED.phrase,
            matching = EXCLUDED.matching,
            whole_message = EXCLUDED.whole_message,
            when_tagged = EXCLUDED.when_tagged,
            source_topic = EXCLUDED.source_topic,
            bot_name = EXCLUDED.bot_name,
            added_by_user_id = EXCLUDED.added_by_user_id
        RETURNING id
        "#,
        response.phrase.as_str(),
        StoredMatching::from(response.matching) as StoredMatching,
        is_whole_message(response.extent),
        is_when_tagged(response.tagging),
        stored_id(topic.channel.0)?,
        topic.name.as_str(),
        response.bot.as_deref().map(String::as_str),
        stored_id(response.added_by.0)?,
    )
    .fetch_one(connection)
    .await
}

async fn replace_places(
    connection: &mut PgConnection,
    id: i64,
    places: &[Place],
) -> Result<(), sqlx::Error> {
    let (channels, topics) = stored_places(places)?;
    sqlx::query!("DELETE FROM response_places WHERE response_id = $1", id)
        .execute(&mut *connection)
        .await?;
    sqlx::query!(
        r#"
        INSERT INTO response_places (response_id, channel_id, topic)
        SELECT $1, channel_id, topic FROM UNNEST($2::BIGINT[], $3::TEXT[]) AS place (channel_id, topic)
        ON CONFLICT DO NOTHING
        "#,
        id,
        &channels,
        &topics as &[Option<String>],
    )
    .execute(connection)
    .await?;
    Ok(())
}

async fn move_places(
    connection: &mut PgConnection,
    from: &ChannelTopic,
    to: &ChannelTopic,
) -> Result<Vec<i64>, sqlx::Error> {
    sqlx::query_scalar!(
        r#"
        WITH duplicates AS (
            DELETE FROM response_places AS here
            WHERE here.channel_id = $1 AND lower(here.topic) = lower($2)
                AND EXISTS (
                    SELECT FROM response_places AS there
                    WHERE there.response_id = here.response_id
                        AND there.channel_id = $3
                        AND lower(there.topic) = lower($4)
                        AND NOT (there.channel_id = $1 AND lower(there.topic) = lower($2))
                )
            RETURNING response_id
        ),
        moved AS (
            UPDATE response_places SET channel_id = $3, topic = $4
            WHERE channel_id = $1 AND lower(topic) = lower($2)
                AND response_id NOT IN (SELECT response_id FROM duplicates)
            RETURNING response_id
        )
        SELECT response_id AS "response_id!" FROM moved
        UNION SELECT response_id FROM duplicates
        "#,
        stored_id(from.channel.0)?,
        from.name.as_str(),
        stored_id(to.channel.0)?,
        to.name.as_str(),
    )
    .fetch_all(connection)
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
        SELECT id, phrase, matching AS "matching: StoredMatching", whole_message, when_tagged,
            source_message_id, source_channel_id, source_topic, bot_name,
            ARRAY(
                SELECT channel_id FROM response_places AS place
                WHERE place.response_id = responses.id
                ORDER BY channel_id, topic NULLS FIRST
            ) AS "place_channels!",
            ARRAY(
                SELECT topic FROM response_places AS place
                WHERE place.response_id = responses.id
                ORDER BY channel_id, topic NULLS FIRST
            ) AS "place_topics!: Vec<Option<String>>"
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
        let mut transaction = self.pool.begin().await?;
        let id = match &response.source {
            Source::Message(message) => add_message(&mut transaction, &response, *message).await?,
            Source::Topic(topic) => add_topic(&mut transaction, &response, topic).await?,
        };
        replace_places(&mut transaction, id, &response.places).await?;
        transaction.commit().await?;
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
        let mut moved = move_sources(&mut transaction, from, to).await?;
        moved.extend(move_places(&mut transaction, from, to).await?);
        let moved = select(&mut transaction, None, Some(&moved)).await?;
        transaction.commit().await?;
        Ok(Followed { moved, dropped })
    }
}

#[cfg(test)]
mod tests;
