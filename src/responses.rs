use crate::chat::{MessageId, MessageText};

mod commands;
mod config;
mod cooldown;
mod link;
mod model;
mod phrase;
mod postgres;
mod responder;

pub use commands::ResponseCommands;
pub use config::Config;
pub use postgres::PostgresResponses;
pub use responder::Responder;

#[derive(Debug, thiserror::Error)]
pub enum ReadError {
    #[error("the message does not exist or the bot cannot see it")]
    Unreadable,
    #[error("could not read the message")]
    Failed(#[source] Box<dyn std::error::Error + Send + Sync>),
}

pub trait MessageReader: Send + Sync + 'static {
    fn read(&self, id: MessageId) -> impl Future<Output = Result<MessageText, ReadError>> + Send;
}
