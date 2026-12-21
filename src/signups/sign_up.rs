use crate::accounts::LinkingStep;
use crate::chat::{Emoji, MessageId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SignUp {
    pub announcement: Option<MessageId>,
    pub linking: Option<Linking>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linking {
    Automatic,
    Waiting,
    ByHand,
}

impl SignUp {
    #[must_use]
    pub(super) const fn announced(self, announcement: MessageId) -> Self {
        Self {
            announcement: Some(announcement),
            ..self
        }
    }

    #[must_use]
    pub(super) fn after(self, step: LinkingStep) -> Option<Self> {
        let linking = match step {
            LinkingStep::LinkedOnJoining => Linking::Automatic,
            LinkingStep::SentLinkOnJoining => Linking::Waiting,
            LinkingStep::LinkedSharedAccount if self.linking == Some(Linking::Waiting) => {
                Linking::ByHand
            }
            LinkingStep::LinkedSharedAccount => return None,
        };
        Some(Self {
            linking: Some(linking),
            ..self
        })
    }

    #[must_use]
    pub(super) const fn shown(self) -> Option<(MessageId, Linking)> {
        match (self.announcement, self.linking) {
            (Some(announcement), Some(linking)) => Some((announcement, linking)),
            _ => None,
        }
    }
}

impl Linking {
    #[must_use]
    pub(super) const fn added(self) -> &'static [Emoji] {
        match self {
            Self::Automatic => &[Emoji::Check, Emoji::Robot],
            Self::Waiting => &[Emoji::Hourglass],
            Self::ByHand => &[Emoji::Check, Emoji::RaisingHand],
        }
    }

    #[must_use]
    pub(super) const fn removed(self) -> &'static [Emoji] {
        match self {
            Self::Automatic | Self::Waiting => &[],
            Self::ByHand => &[Emoji::Hourglass],
        }
    }
}
