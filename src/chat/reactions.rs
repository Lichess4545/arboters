use super::message::MessageId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Emoji {
    Check,
    Robot,
    Hourglass,
    RaisingHand,
}

#[derive(Debug, thiserror::Error)]
#[error("failed to change the reactions on message {}", message.0)]
pub struct ReactionError {
    pub message: MessageId,
    #[source]
    pub cause: Box<dyn std::error::Error + Send + Sync>,
}

pub trait Reactions: Send + Sync + 'static {
    fn react(
        &self,
        message: MessageId,
        emoji: Emoji,
    ) -> impl Future<Output = Result<(), ReactionError>> + Send;

    fn unreact(
        &self,
        message: MessageId,
        emoji: Emoji,
    ) -> impl Future<Output = Result<(), ReactionError>> + Send;
}
