use crate::chat::{Conversation, DeliveryError, MessageId, Messenger, OutgoingMessage};

use super::Config;
use super::api::{Api, ApiError};

#[derive(Clone, Debug)]
pub struct ZulipMessenger {
    api: Api,
}

impl ZulipMessenger {
    #[must_use]
    pub fn new(http: reqwest::Client, config: &Config) -> Self {
        Self {
            api: Api::new(http, config),
        }
    }

    pub async fn post(
        &self,
        conversation: &Conversation,
        message: &OutgoingMessage,
    ) -> Result<MessageId, DeliveryError> {
        self.api
            .send_message(conversation, message)
            .await
            .map_err(failure(conversation))
    }

    pub async fn edit(&self, id: MessageId, message: &OutgoingMessage) -> Result<(), ApiError> {
        self.api.edit_message(id, message).await
    }

    pub(super) const fn api(&self) -> &Api {
        &self.api
    }
}

impl Messenger for ZulipMessenger {
    async fn send(
        &self,
        conversation: &Conversation,
        message: &OutgoingMessage,
    ) -> Result<(), DeliveryError> {
        self.post(conversation, message).await.map(|_| ())
    }
}

fn failure(conversation: &Conversation) -> impl Fn(ApiError) -> DeliveryError + '_ {
    |error| DeliveryError {
        conversation: conversation.clone(),
        cause: Box::new(error),
    }
}

#[cfg(test)]
mod tests;
