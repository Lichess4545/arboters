use std::convert::Infallible;
use std::time::Duration;

use futures::future::{BoxFuture, join_all};
use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::message::{Context, Message};

use crate::chat::{IncomingMessage, OutgoingMessage};
use crate::telemetry::{actor_name, cause_of};

mod config;
mod confirmations;
mod handling;
mod help;
mod listener;
mod postgres;
mod proposing;
mod reply;

pub use config::Config;
pub use confirmations::{Confirmations, ConfirmationsError};
pub use handling::{Handling, Unproposed};
pub use help::{Entry, Help, Section, asked_for_help};
pub use listener::Listener;
pub use postgres::PostgresConfirmations;
pub use proposing::Confirmed;
pub use reply::{CommandReply, Confirm, Proposal, Proposer, Replied};

use help::contents;

pub(crate) const UNRECOGNIZED: &str =
    "I don't know that command. Send `help` to see the commands I know.";

#[derive(Debug)]
pub struct Commands<C> {
    listeners: Vec<Listener>,
    confirmations: C,
    confirmation_lifetime: Duration,
}

impl<C: Confirmations> Commands<C> {
    #[must_use]
    pub const fn new(
        listeners: Vec<Listener>,
        confirmations: C,
        confirmation_lifetime: Duration,
    ) -> Self {
        Self {
            listeners,
            confirmations,
            confirmation_lifetime,
        }
    }

    async fn record(&self, replied: &Replied) -> Result<(), ConfirmationsError> {
        if replied.proposals.is_empty() {
            self.confirmations.withdraw(replied.reply).await
        } else {
            self.confirmations
                .propose(replied, self.confirmation_lifetime)
                .await
        }
    }

    async fn taken(&self, confirm: Confirm) -> Vec<Proposal> {
        self.confirmations
            .take(confirm)
            .await
            .unwrap_or_else(|error| {
                tracing::error!(error = %error, error.cause = cause_of(&error), zulip_message_id = confirm.reply.0, "could not take a confirmation");
                None
            })
            .unwrap_or_default()
    }

    fn confirmed(
        &self,
        proposal: &Proposal,
    ) -> Option<BoxFuture<'static, Option<OutgoingMessage>>> {
        let confirmed = self
            .listeners
            .iter()
            .find_map(|listener| listener.confirm(proposal));
        if confirmed.is_none() {
            tracing::warn!(
                proposer = %proposal.proposer(),
                "no listener confirms a proposal"
            );
        }
        confirmed
    }
}

impl<C: Confirmations> Actor for Commands<C> {
    type Args = Self;
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        commands: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(commands))
    }
}

impl<C: Confirmations> Message<IncomingMessage> for Commands<C> {
    type Reply = CommandReply;

    async fn handle(
        &mut self,
        message: IncomingMessage,
        _: &mut Context<Self, Self::Reply>,
    ) -> CommandReply {
        let matched = self
            .listeners
            .iter()
            .filter_map(|listener| listener.hear(&message));
        let handlings = join_all(matched).await;
        let answers: Vec<&str> = handlings.iter().filter_map(Handling::answer).collect();
        if !answers.is_empty() {
            tracing::info!(
                chat_user_id = message.sender.0,
                answers = answers.len(),
                "command answered"
            );
            let answer = OutgoingMessage::new(answers.join("\n\n"));
            let proposals = handlings
                .into_iter()
                .filter_map(Handling::proposal)
                .collect();
            return CommandReply::new(answer, message.sender, proposals);
        }
        let entries: Vec<Entry> = handlings
            .iter()
            .flat_map(Handling::entries)
            .filter(|entry| entry.section.shown_to(message.role))
            .copied()
            .collect();
        let markdown = if entries.is_empty() {
            tracing::info!(chat_user_id = message.sender.0, "command not recognized");
            UNRECOGNIZED.to_owned()
        } else {
            tracing::info!(chat_user_id = message.sender.0, "help contents sent");
            contents(&entries)
        };
        CommandReply::new(OutgoingMessage::new(markdown), message.sender, Vec::new())
    }
}

impl<C: Confirmations> Message<Replied> for Commands<C> {
    type Reply = ();

    async fn handle(&mut self, replied: Replied, _: &mut Context<Self, Self::Reply>) {
        if let Err(error) = self.record(&replied).await {
            tracing::error!(error = %error, error.cause = cause_of(&error), zulip_message_id = replied.reply.0, "could not record what a reply proposes");
        }
    }
}

impl<C: Confirmations> Message<Confirm> for Commands<C> {
    type Reply = Option<OutgoingMessage>;

    async fn handle(
        &mut self,
        confirm: Confirm,
        _: &mut Context<Self, Self::Reply>,
    ) -> Option<OutgoingMessage> {
        let proposals = self.taken(confirm).await;
        let confirmed = proposals
            .iter()
            .filter_map(|proposal| self.confirmed(proposal));
        let answers: Vec<OutgoingMessage> =
            join_all(confirmed).await.into_iter().flatten().collect();
        joined(&answers)
    }
}

fn joined(answers: &[OutgoingMessage]) -> Option<OutgoingMessage> {
    let markdown: Vec<&str> = answers.iter().map(OutgoingMessage::markdown).collect();
    (!markdown.is_empty()).then(|| OutgoingMessage::new(markdown.join("\n\n")))
}

#[cfg(test)]
mod tests;
