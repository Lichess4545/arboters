use std::fmt;

use futures::future::BoxFuture;
use kameo::actor::ReplyRecipient;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::chat::{IncomingMessage, OutgoingMessage, Proposal, Proposer};
use crate::telemetry::cause_of;

use super::{Handling, Hear, metrics};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirmed<P>(pub P);

pub(super) struct ProposingDomain<T: Send + 'static, F, P: Send + 'static> {
    pub(super) parse: F,
    pub(super) answerer: ReplyRecipient<T, Handling<P>>,
    pub(super) proposer: Proposer,
    pub(super) confirmer: ReplyRecipient<Confirmed<P>, OutgoingMessage>,
}

impl<T, F, P> Hear for ProposingDomain<T, F, P>
where
    T: fmt::Debug + Send + 'static,
    F: Fn(&IncomingMessage) -> Option<T> + Send + Sync,
    P: Serialize + DeserializeOwned + Send + Sync + 'static,
{
    fn hear(&self, message: &IncomingMessage) -> Option<BoxFuture<'static, Handling<Proposal>>> {
        let found = (self.parse)(message)?;
        let answerer = self.answerer.clone();
        let proposer = self.proposer;
        Some(Box::pin(async move {
            answerer
                .ask(found)
                .await
                .unwrap_or_else(|error| {
                    tracing::warn!(error = %error, error.cause = cause_of(&error), proposer = proposer.0, "listener failed to take a command");
                    Handling::Declined
                })
                .proposing(|prompt, terms| stored(proposer, prompt, &terms))
        }))
    }

    fn confirm(&self, proposal: &Proposal) -> Option<BoxFuture<'static, Option<OutgoingMessage>>> {
        if !proposal.is_from(self.proposer) {
            return None;
        }
        let terms = read(proposal)?;
        let confirmer = self.confirmer.clone();
        let proposer = self.proposer;
        Some(Box::pin(async move {
            confirmer
                .ask(Confirmed(terms))
                .await
                .inspect(|_| metrics::confirmed(proposer))
                .inspect_err(|error| {
                    tracing::warn!(error = %error, error.cause = cause_of(error), proposer = proposer.0, "listener failed to take a confirmation");
                })
                .ok()
        }))
    }
}

fn stored<P: Serialize>(
    proposer: Proposer,
    prompt: OutgoingMessage,
    terms: &P,
) -> Handling<Proposal> {
    match serde_json::to_value(terms) {
        Ok(terms) => {
            metrics::proposed(proposer);
            Handling::Proposed(prompt, Proposal::new(proposer, terms))
        }
        Err(error) => {
            tracing::error!(error = %error, error.cause = cause_of(&error), proposer = proposer.0, "could not store a proposal");
            Handling::Answered(prompt)
        }
    }
}

fn read<P: DeserializeOwned>(proposal: &Proposal) -> Option<P> {
    P::deserialize(proposal.terms())
        .inspect_err(|error| {
            tracing::error!(error = %error, error.cause = cause_of(error), proposer = proposal.proposer(), "could not read a stored proposal");
        })
        .ok()
}
