use sqlx::PgPool;

use crate::chat::{ChannelName, ChatUserId, TopicName};
use crate::game_monitor::{League, league};

use super::model::{Intent, NewRegistration, Place, Registration, RegistrationId};
use super::{LeagueChannels, LeagueChannelsError};

#[derive(Clone, Debug)]
pub struct PostgresLeagueChannels {
    pool: PgPool,
}

impl PostgresLeagueChannels {
    #[must_use]
    pub const fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "league_channel_intent", rename_all = "snake_case")]
enum StoredIntent {
    Games,
    Scheduling,
}

impl From<Intent> for StoredIntent {
    fn from(intent: Intent) -> Self {
        match intent {
            Intent::Games => Self::Games,
            Intent::Scheduling => Self::Scheduling,
        }
    }
}

impl From<StoredIntent> for Intent {
    fn from(intent: StoredIntent) -> Self {
        match intent {
            StoredIntent::Games => Self::Games,
            StoredIntent::Scheduling => Self::Scheduling,
        }
    }
}

fn stored_place(place: &Place) -> (&str, Option<&str>) {
    match place {
        Place::Channel(channel) => (channel.as_str(), None),
        Place::Topic { channel, topic } => (channel.as_str(), Some(topic.as_str())),
    }
}

fn place_from(channel: &str, topic: Option<&str>) -> Result<Place, sqlx::Error> {
    let channel = ChannelName::try_new(channel).map_err(undecodable)?;
    Ok(match topic {
        None => Place::Channel(channel),
        Some(topic) => Place::Topic {
            channel,
            topic: TopicName::try_new(topic).map_err(undecodable)?,
        },
    })
}

struct StoredRegistration {
    id: i64,
    league_source: String,
    league_key: String,
    intent: StoredIntent,
    channel: String,
    topic: Option<String>,
}

impl StoredRegistration {
    fn decoded(self) -> Result<Registration, sqlx::Error> {
        Ok(Registration {
            id: RegistrationId(self.id),
            league: League {
                source: league::Source::new(self.league_source),
                key: league::Key::new(self.league_key),
            },
            intent: self.intent.into(),
            place: place_from(&self.channel, self.topic.as_deref())?,
        })
    }
}

fn decoded(rows: Vec<StoredRegistration>) -> Result<Vec<Registration>, sqlx::Error> {
    rows.into_iter().map(StoredRegistration::decoded).collect()
}

fn stored_user_id(user_id: ChatUserId) -> Result<i64, sqlx::Error> {
    i64::try_from(user_id.0).map_err(|error| sqlx::Error::Encode(Box::new(error)))
}

fn undecodable(error: impl std::error::Error + Send + Sync + 'static) -> sqlx::Error {
    sqlx::Error::Decode(Box::new(error))
}

impl LeagueChannels for PostgresLeagueChannels {
    async fn register(
        &self,
        registration: NewRegistration,
    ) -> Result<RegistrationId, LeagueChannelsError> {
        let (channel, topic) = stored_place(&registration.place);
        let id = sqlx::query_scalar!(
            r#"
            INSERT INTO league_channels
                (league_source, league_key, intent, channel, topic, registered_by_user_id)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (league_source, league_key, intent, lower(channel), lower(topic))
            DO UPDATE SET
                channel = EXCLUDED.channel,
                topic = EXCLUDED.topic,
                registered_by_user_id = EXCLUDED.registered_by_user_id
            RETURNING id
            "#,
            registration.league.source.as_str(),
            registration.league.key.as_str(),
            StoredIntent::from(registration.intent) as StoredIntent,
            channel,
            topic,
            stored_user_id(registration.registered_by)?,
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(RegistrationId(id))
    }

    async fn list(&self) -> Result<Vec<Registration>, LeagueChannelsError> {
        let rows = sqlx::query_as!(
            StoredRegistration,
            r#"
            SELECT id, league_source, league_key, intent AS "intent: StoredIntent", channel, topic
            FROM league_channels
            ORDER BY lower(channel), lower(topic) NULLS FIRST, league_source, league_key, intent
            "#
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(decoded(rows)?)
    }

    async fn remove(&self, id: RegistrationId) -> Result<bool, LeagueChannelsError> {
        let deleted = sqlx::query!("DELETE FROM league_channels WHERE id = $1", id.0)
            .execute(&self.pool)
            .await?;
        Ok(deleted.rows_affected() > 0)
    }

    async fn registered_at(
        &self,
        channel: &ChannelName,
        topic: &TopicName,
        intent: Intent,
    ) -> Result<Vec<Registration>, LeagueChannelsError> {
        let rows = sqlx::query_as!(
            StoredRegistration,
            r#"
            SELECT id, league_source, league_key, intent AS "intent: StoredIntent", channel, topic
            FROM league_channels
            WHERE intent = $3
                AND lower(channel) = lower($1)
                AND (topic IS NULL OR lower(topic) = lower($2))
            ORDER BY league_source, league_key
            "#,
            channel.as_str(),
            topic.as_str(),
            StoredIntent::from(intent) as StoredIntent,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(decoded(rows)?)
    }
}

#[cfg(test)]
mod tests;
