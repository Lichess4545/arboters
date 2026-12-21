use kameo::Reply;

use crate::chat::OutgoingMessage;

use super::Entry;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unproposed {}

#[derive(Clone, Debug, PartialEq, Eq, Reply)]
pub enum Handling<P: Send + 'static = Unproposed> {
    Answered(OutgoingMessage),
    Proposed(OutgoingMessage, P),
    Contents(&'static [Entry]),
    Declined,
}

impl<P: Send + 'static> Handling<P> {
    #[must_use]
    pub const fn answered(markdown: String) -> Self {
        Self::Answered(OutgoingMessage::new(markdown))
    }

    pub(super) fn answer(&self) -> Option<&str> {
        match self {
            Self::Answered(answer) | Self::Proposed(answer, _) => Some(answer.markdown()),
            Self::Contents(_) | Self::Declined => None,
        }
    }

    pub(super) fn proposal(self) -> Option<P> {
        match self {
            Self::Proposed(_, proposal) => Some(proposal),
            Self::Answered(_) | Self::Contents(_) | Self::Declined => None,
        }
    }

    pub(super) const fn entries(&self) -> &'static [Entry] {
        match self {
            Self::Contents(entries) => entries,
            Self::Answered(_) | Self::Proposed(..) | Self::Declined => &[],
        }
    }

    pub(super) fn proposing<Q: Send + 'static>(
        self,
        propose: impl FnOnce(OutgoingMessage, P) -> Handling<Q>,
    ) -> Handling<Q> {
        match self {
            Self::Answered(answer) => Handling::Answered(answer),
            Self::Proposed(prompt, proposal) => propose(prompt, proposal),
            Self::Contents(entries) => Handling::Contents(entries),
            Self::Declined => Handling::Declined,
        }
    }
}
