use kameo::Reply;
use serde::{Deserialize, Serialize};

use super::conversation::ChatUserId;
use super::message::MessageId;
use super::outgoing::OutgoingMessage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Proposer(pub &'static str);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Proposal {
    proposer: String,
    terms: serde_json::Value,
}

impl Proposal {
    #[must_use]
    pub fn new(proposer: Proposer, terms: serde_json::Value) -> Self {
        Self {
            proposer: proposer.0.to_owned(),
            terms,
        }
    }

    #[must_use]
    pub fn proposer(&self) -> &str {
        &self.proposer
    }

    #[must_use]
    pub fn is_from(&self, proposer: Proposer) -> bool {
        self.proposer == proposer.0
    }

    #[must_use]
    pub const fn terms(&self) -> &serde_json::Value {
        &self.terms
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Reply)]
pub struct CommandReply {
    pub message: OutgoingMessage,
    pub confirmer: ChatUserId,
    pub proposals: Vec<Proposal>,
}

impl CommandReply {
    #[must_use]
    pub fn markdown(&self) -> &str {
        self.message.markdown()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replied {
    pub reply: MessageId,
    pub confirmer: ChatUserId,
    pub proposals: Vec<Proposal>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub reply: MessageId,
    pub confirmer: ChatUserId,
}
