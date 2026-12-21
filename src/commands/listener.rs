use std::fmt;

use futures::future::BoxFuture;
use kameo::actor::ReplyRecipient;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::chat::{IncomingMessage, OutgoingMessage};
use crate::telemetry::cause_of;

use super::proposing::ProposingDomain;
use super::{Confirmed, Handling, Proposal, Proposer};

pub(super) trait Hear: Send + Sync {
    fn hear(&self, message: &IncomingMessage) -> Option<BoxFuture<'static, Handling<Proposal>>>;

    fn confirm(&self, proposal: &Proposal) -> Option<BoxFuture<'static, Option<OutgoingMessage>>>;
}

struct Domain<T: Send + 'static, F> {
    parse: F,
    answerer: ReplyRecipient<T, Handling>,
}

impl<T, F> Hear for Domain<T, F>
where
    T: fmt::Debug + Send + 'static,
    F: Fn(&IncomingMessage) -> Option<T> + Send + Sync,
{
    fn hear(&self, message: &IncomingMessage) -> Option<BoxFuture<'static, Handling<Proposal>>> {
        let found = (self.parse)(message)?;
        let answerer = self.answerer.clone();
        Some(Box::pin(async move {
            answerer
                .ask(found)
                .await
                .unwrap_or_else(|error| {
                    tracing::warn!(error = %error, error.cause = cause_of(&error), "listener failed to take a command");
                    Handling::Declined
                })
                .proposing(|_, unproposed| match unproposed {})
        }))
    }

    fn confirm(&self, _: &Proposal) -> Option<BoxFuture<'static, Option<OutgoingMessage>>> {
        None
    }
}

pub struct Listener(Box<dyn Hear>);

impl Listener {
    #[must_use]
    pub fn new<T, F>(parse: F, answerer: ReplyRecipient<T, Handling>) -> Self
    where
        T: fmt::Debug + Send + 'static,
        F: Fn(&IncomingMessage) -> Option<T> + Send + Sync + 'static,
    {
        Self(Box::new(Domain { parse, answerer }))
    }

    #[must_use]
    pub fn proposing<T, F, P>(
        parse: F,
        answerer: ReplyRecipient<T, Handling<P>>,
        proposer: Proposer,
        confirmer: ReplyRecipient<Confirmed<P>, OutgoingMessage>,
    ) -> Self
    where
        T: fmt::Debug + Send + 'static,
        F: Fn(&IncomingMessage) -> Option<T> + Send + Sync + 'static,
        P: Serialize + DeserializeOwned + Send + Sync + 'static,
    {
        Self(Box::new(ProposingDomain {
            parse,
            answerer,
            proposer,
            confirmer,
        }))
    }

    pub(super) fn hear(
        &self,
        message: &IncomingMessage,
    ) -> Option<BoxFuture<'static, Handling<Proposal>>> {
        self.0.hear(message)
    }

    pub(super) fn confirm(
        &self,
        proposal: &Proposal,
    ) -> Option<BoxFuture<'static, Option<OutgoingMessage>>> {
        self.0.confirm(proposal)
    }
}

impl fmt::Debug for Listener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Listener").finish_non_exhaustive()
    }
}
