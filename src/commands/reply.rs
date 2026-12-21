use kameo::Reply;
use nutype::nutype;
use serde::{Deserialize, Serialize};

use crate::chat::{ChatUserId, MessageId, OutgoingMessage};

#[nutype(derive(Debug, Clone, PartialEq, Eq, Display, Serialize, Deserialize))]
pub struct Proposer(String);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    proposer: Proposer,
    terms: serde_json::Value,
}

impl Proposal {
    #[must_use]
    pub const fn new(proposer: Proposer, terms: serde_json::Value) -> Self {
        Self { proposer, terms }
    }

    #[must_use]
    pub const fn proposer(&self) -> &Proposer {
        &self.proposer
    }

    #[must_use]
    pub fn is_from(&self, proposer: &Proposer) -> bool {
        self.proposer == *proposer
    }

    #[must_use]
    pub const fn terms(&self) -> &serde_json::Value {
        &self.terms
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Reply)]
pub struct CommandReply {
    pub(super) message: OutgoingMessage,
    pub(super) confirmer: ChatUserId,
    pub(super) proposals: Vec<Proposal>,
}

impl CommandReply {
    #[must_use]
    pub const fn new(
        message: OutgoingMessage,
        confirmer: ChatUserId,
        proposals: Vec<Proposal>,
    ) -> Self {
        Self {
            message,
            confirmer,
            proposals,
        }
    }

    #[must_use]
    pub const fn message(&self) -> &OutgoingMessage {
        &self.message
    }

    #[must_use]
    pub fn markdown(&self) -> &str {
        self.message.markdown()
    }

    #[must_use]
    pub fn shown_at(self, reply: MessageId) -> Replied {
        Replied {
            reply,
            confirmer: self.confirmer,
            proposals: self.proposals,
        }
    }

    #[must_use]
    pub fn withdrawn_from(self, reply: MessageId) -> Replied {
        Replied {
            reply,
            confirmer: self.confirmer,
            proposals: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replied {
    pub(super) reply: MessageId,
    pub(super) confirmer: ChatUserId,
    pub(super) proposals: Vec<Proposal>,
}

impl Replied {
    #[must_use]
    pub const fn reply(&self) -> MessageId {
        self.reply
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub reply: MessageId,
    pub confirmer: ChatUserId,
}
