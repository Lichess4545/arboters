use super::conversation::Conversation;
use super::outgoing::OutgoingMessage;

#[derive(Debug, thiserror::Error)]
#[error("failed to deliver message to {conversation:?}")]
pub struct DeliveryError {
    conversation: Conversation,
    #[source]
    cause: Box<dyn std::error::Error + Send + Sync>,
}

impl DeliveryError {
    #[must_use]
    pub fn new(
        conversation: Conversation,
        cause: impl std::error::Error + Send + Sync + 'static,
    ) -> Self {
        Self {
            conversation,
            cause: Box::new(cause),
        }
    }
}

pub trait Messenger: Send + Sync + 'static {
    fn send(
        &self,
        conversation: &Conversation,
        message: &OutgoingMessage,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send;
}
