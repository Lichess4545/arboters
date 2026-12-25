use kameo::error::SendError;

use crate::chat::{MessageId, MessageText, Overhear};

mod commands;
mod config;
mod cooldown;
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
pub use phrase::{Matching, Phrase, PhraseError};
pub use postgres::PostgresResponses;
pub use responder::Responder;

use model::{NewResponse, Response, ResponseId};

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
}

#[derive(Debug, thiserror::Error)]
#[error("the responder could not overhear the inbox")]
pub struct InboxUnavailable(#[from] SendError<Overhear>);
