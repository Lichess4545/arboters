use std::convert::Infallible;
use std::fmt;
use std::time::Duration;

use futures::future::{BoxFuture, join_all};
use kameo::actor::{ActorRef, ReplyRecipient};
use kameo::message::{Context, Message};
use kameo::{Actor, Reply};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::time::Instant;

use crate::chat::spelling::{Found, closest};
use crate::chat::{
    CommandReply, Confirm, IncomingMessage, OutgoingMessage, Proposal, Proposer, Replied, Role,
};
use crate::telemetry::{actor_name, cause_of};

mod config;
mod confirmations;
pub mod metrics;
mod postgres;
mod proposing;

pub use config::Config;
pub use confirmations::{Confirmations, ConfirmationsError};
pub use postgres::PostgresConfirmations;
pub use proposing::Confirmed;

use proposing::ProposingDomain;

pub(crate) const UNRECOGNIZED: &str =
    "I don't know that command. Send `help` to see the commands I know.";
const HELP: &str = "help";
const DETAILS: &str = "Send `help <command>` for details.";

trait Hear: Send + Sync {
    fn hear(&self, message: &IncomingMessage) -> Option<BoxFuture<'static, Handling<Proposal>>>;

    fn confirm(&self, proposal: &Proposal) -> Option<BoxFuture<'static, Option<OutgoingMessage>>>;
}

struct Domain<T: Send + 'static, P> {
    parse: P,
    answerer: ReplyRecipient<T, Handling>,
}

impl<T, P> Hear for Domain<T, P>
where
    T: fmt::Debug + Send + 'static,
    P: Fn(&IncomingMessage) -> Option<T> + Send + Sync,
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

    fn answer(&self) -> Option<&str> {
        match self {
            Self::Answered(answer) | Self::Proposed(answer, _) => Some(answer.markdown()),
            Self::Contents(_) | Self::Declined => None,
        }
    }

    fn proposal(self) -> Option<P> {
        match self {
            Self::Proposed(_, proposal) => Some(proposal),
            Self::Answered(_) | Self::Contents(_) | Self::Declined => None,
        }
    }

    const fn entries(&self) -> &'static [Entry] {
        match self {
            Self::Contents(entries) => entries,
            Self::Answered(_) | Self::Proposed(..) | Self::Declined => &[],
        }
    }

    fn proposing<Q: Send + 'static>(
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Everyone,
    Moderators,
}

impl Section {
    const fn shown_to(self, role: Role) -> bool {
        match self {
            Self::Everyone => true,
            Self::Moderators => role.moderates(),
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Everyone => "**Commands**",
            Self::Moderators => "**Moderator commands**",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub section: Section,
    pub command: &'static str,
    pub summary: &'static str,
}

impl fmt::Display for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "- `{}`: {}", self.command, self.summary)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Help<T> {
    Contents,
    Page(T),
}

pub fn asked_for_help<'a, T>(
    text: &str,
    pages: impl IntoIterator<Item = (&'a str, T)>,
) -> Option<Help<T>> {
    let mut words = text.split_whitespace().map(str::to_lowercase);
    if words.next()? != HELP {
        return None;
    }
    let Some(command) = words.next() else {
        return Some(Help::Contents);
    };
    Some(match closest(&command, pages) {
        Found::One(page) => Help::Page(page),
        Found::Several(_) | Found::Nothing => Help::Contents,
    })
}

fn contents(entries: &[Entry]) -> String {
    let sections: Vec<String> = [Section::Everyone, Section::Moderators]
        .into_iter()
        .filter_map(|section| listed(section, entries))
        .collect();
    format!("{}\n\n{DETAILS}", sections.join("\n\n"))
}

fn listed(section: Section, entries: &[Entry]) -> Option<String> {
    let lines: Vec<String> = entries
        .iter()
        .filter(|entry| entry.section == section)
        .map(ToString::to_string)
        .collect();
    (!lines.is_empty()).then(|| format!("{}\n{}", section.title(), lines.join("\n")))
}

pub struct Listener(Box<dyn Hear>);

impl Listener {
    #[must_use]
    pub fn new<T, P>(parse: P, answerer: ReplyRecipient<T, Handling>) -> Self
    where
        T: fmt::Debug + Send + 'static,
        P: Fn(&IncomingMessage) -> Option<T> + Send + Sync + 'static,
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
}

impl fmt::Debug for Listener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Listener").finish_non_exhaustive()
    }
}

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
            .find_map(|Listener(listener)| listener.confirm(proposal));
        if confirmed.is_none() {
            tracing::warn!(
                proposer = proposal.proposer(),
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
        let started = Instant::now();
        let matched = self
            .listeners
            .iter()
            .filter_map(|Listener(listener)| listener.hear(&message));
        let handlings = join_all(matched).await;
        let answers: Vec<&str> = handlings.iter().filter_map(Handling::answer).collect();
        if !answers.is_empty() {
            metrics::answered(started.elapsed());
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
            return CommandReply {
                message: answer,
                confirmer: message.sender,
                proposals,
            };
        }
        let entries: Vec<Entry> = handlings
            .iter()
            .flat_map(Handling::entries)
            .filter(|entry| entry.section.shown_to(message.role))
            .copied()
            .collect();
        let markdown = if entries.is_empty() {
            metrics::unrecognized(started.elapsed());
            tracing::info!(chat_user_id = message.sender.0, "command not recognized");
            UNRECOGNIZED.to_owned()
        } else {
            metrics::help_sent(started.elapsed());
            tracing::info!(chat_user_id = message.sender.0, "help contents sent");
            contents(&entries)
        };
        CommandReply {
            message: OutgoingMessage::new(markdown),
            confirmer: message.sender,
            proposals: Vec::new(),
        }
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
