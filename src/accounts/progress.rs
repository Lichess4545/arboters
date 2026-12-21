use crate::chat::ChatUserId;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkingProgress {
    pub chat_user: ChatUserId,
    pub step: LinkingStep,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkingStep {
    LinkedOnJoining,
    SentLinkOnJoining,
    LinkedSharedAccount,
}
