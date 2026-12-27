use std::fmt;

use nutype::nutype;

use crate::chat::{ChannelId, ChannelTopic, ChatUserId, MessageId, MessageText, TopicName};

use super::phrase::{Extent, Matching, Phrase};
use super::tag::{Heard, Tagging};
use super::{Chat, ReadError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResponseId(pub i64);

impl fmt::Display for ResponseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[nutype(
    validate(predicate = is_bot_name),
    derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deref, Display)
)]
pub struct BotName(String);

fn is_bot_name(candidate: &str) -> bool {
    !candidate.is_empty()
        && candidate.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Message(MessageId),
    Topic(ChannelTopic),
}

impl Source {
    pub async fn messages(&self, chat: &impl Chat) -> Result<Vec<MessageText>, ReadError> {
        let messages = match self {
            Self::Message(id) => vec![chat.read(*id).await?],
            Self::Topic(topic) => chat.read_topic(topic).await?,
        };
        if messages.is_empty() {
            return Err(ReadError::Unreadable);
        }
        Ok(messages)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Channel(ChannelId),
    Topic(ChannelTopic),
}

impl Place {
    fn holds(&self, channel: ChannelId, topic: &TopicName) -> bool {
        match self {
            Self::Channel(id) => *id == channel,
            Self::Topic(place) => {
                place.channel == channel && place.name.to_lowercase() == topic.to_lowercase()
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewResponse {
    pub phrase: Phrase,
    pub matching: Matching,
    pub extent: Extent,
    pub tagging: Tagging,
    pub source: Source,
    pub bot: Option<BotName>,
    pub places: Vec<Place>,
    pub added_by: ChatUserId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub id: ResponseId,
    pub phrase: Phrase,
    pub matching: Matching,
    pub extent: Extent,
    pub tagging: Tagging,
    pub source: Source,
    pub bot: Option<BotName>,
    pub places: Vec<Place>,
}

impl Response {
    #[must_use]
    pub fn heard_in(&self, heard: &Heard<'_>) -> bool {
        match self.tagging {
            Tagging::Optional => self.phrase_in(heard.text()),
            Tagging::Required => heard
                .without_tags_of(self.bot.as_ref())
                .is_some_and(|untagged| self.phrase_in(&untagged)),
        }
    }

    fn phrase_in(&self, text: &str) -> bool {
        match self.extent {
            Extent::Anywhere => self.phrase.appears_in(text, self.matching),
            Extent::WholeMessage => self.phrase.is_all_of(text, self.matching),
        }
    }

    #[must_use]
    pub fn answers_in(&self, channel: ChannelId, topic: &TopicName) -> bool {
        self.places.is_empty() || self.places.iter().any(|place| place.holds(channel, topic))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dropped {
    pub id: ResponseId,
    pub kept: ResponseId,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Followed {
    pub moved: Vec<Response>,
    pub dropped: Vec<Dropped>,
}
