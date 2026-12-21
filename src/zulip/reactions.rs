use crate::chat::{Emoji, MessageId, ReactionError, Reactions};

use super::api::ApiError;
use super::messenger::ZulipMessenger;

impl Reactions for ZulipMessenger {
    async fn react(&self, message: MessageId, emoji: Emoji) -> Result<(), ReactionError> {
        self.api()
            .add_reaction(message, emoji)
            .await
            .map_err(failure(message))
    }

    async fn unreact(&self, message: MessageId, emoji: Emoji) -> Result<(), ReactionError> {
        self.api()
            .remove_reaction(message, emoji)
            .await
            .map_err(failure(message))
    }
}

fn failure(message: MessageId) -> impl Fn(ApiError) -> ReactionError {
    move |error| ReactionError {
        message,
        cause: Box::new(error),
    }
}

#[cfg(test)]
mod tests;
