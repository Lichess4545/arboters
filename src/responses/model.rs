use std::fmt;

use crate::chat::{ChannelTopic, ChatUserId, MessageId, MessageText};

use super::phrase::{Matching, Phrase};
use super::{Chat, ReadError};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResponseId(pub i64);

impl fmt::Display for ResponseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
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
pub struct NewResponse {
    pub phrase: Phrase,
    pub matching: Matching,
    pub source: Source,
    pub added_by: ChatUserId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Response {
    pub id: ResponseId,
    pub phrase: Phrase,
    pub matching: Matching,
    pub source: Source,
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
