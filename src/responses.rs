use kameo::error::SendError;

use crate::chat::{ChannelId, ChannelName, ChannelTopic, MessageId, MessageText, Overhear};

mod commands;
mod config;
mod cooldown;
mod follower;
mod link;
pub mod metrics;
mod model;
mod phrase;
mod postgres;
mod responder;
mod shown;
#[cfg(test)]
mod testing;

pub use commands::ResponseCommands;
pub use config::Config;
pub use follower::TopicFollower;
pub use phrase::{Matching, Phrase, PhraseError};
pub use postgres::PostgresResponses;
pub use responder::Responder;

use model::{Followed, NewResponse, Response, ResponseId};

#[derive(Debug, thiserror::Error)]
#[error("responses query failed")]
pub struct ResponsesError(#[from] sqlx::Error);

pub trait Responses: Clone + Send + Sync + 'static {
    fn add(
        &self,
        response: NewResponse,
    ) -> impl Future<Output = Result<ResponseId, ResponsesError>> + Send;

    fn list(
        &self,
        phrase: Option<&Phrase>,
    ) -> impl Future<Output = Result<Vec<Response>, ResponsesError>> + Send;

    fn remove(&self, id: ResponseId) -> impl Future<Output = Result<bool, ResponsesError>> + Send;

    fn follow(
        &self,
        from: &ChannelTopic,
        to: &ChannelTopic,
    ) -> impl Future<Output = Result<Followed, ResponsesError>> + Send;
}

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("the bot can read no message there")]
    Unreadable,
    #[error("could not read from chat")]
    Failed(#[source] Box<dyn std::error::Error + Send + Sync>),
}

pub trait Chat: Send + Sync + 'static {
    fn read(&self, id: MessageId) -> impl Future<Output = Result<MessageText, ReadError>> + Send;

    fn read_topic(
        &self,
        topic: &ChannelTopic,
    ) -> impl Future<Output = Result<Vec<MessageText>, ReadError>> + Send;

    fn join_named(
        &self,
        name: &ChannelName,
    ) -> impl Future<Output = Result<ChannelId, ReadError>> + Send;

    fn join(&self, channel: ChannelId) -> impl Future<Output = Result<(), ReadError>> + Send;

    fn channel_name(
        &self,
        channel: ChannelId,
    ) -> impl Future<Output = Result<ChannelName, ReadError>> + Send;
}

#[derive(Debug, thiserror::Error)]
#[error("the responder could not overhear the inbox")]
pub struct InboxUnavailable(#[from] SendError<Overhear>);
