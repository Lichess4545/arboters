use std::convert::Infallible;
use std::fmt;

use futures::future::{BoxFuture, join_all};
use kameo::actor::{ActorRef, ReplyRecipient};
use kameo::message::{Context, Message};
use kameo::{Actor, Reply};

use crate::chat::spelling::{Found, closest};
use crate::chat::{CommandReply, Confirmation, IncomingMessage, OutgoingMessage, Role};
use crate::telemetry::{actor_name, cause_of};

pub(crate) const UNRECOGNIZED: &str =
    "I don't know that command. Send `help` to see the commands I know.";
const HELP: &str = "help";
const DETAILS: &str = "Send `help <command>` for details.";

trait Hear: Send + Sync {
    fn hear(&self, message: &IncomingMessage) -> Option<BoxFuture<'static, Handling>>;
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
    fn hear(&self, message: &IncomingMessage) -> Option<BoxFuture<'static, Handling>> {
        let found = (self.parse)(message)?;
        let answerer = self.answerer.clone();
        Some(Box::pin(async move {
            answerer.ask(found).await.unwrap_or_else(|error| {
                tracing::warn!(error = %error, error.cause = cause_of(&error), "listener failed to take a command");
                Handling::Declined
            })
        }))
    }
}

#[derive(Debug, Reply)]
pub enum Handling {
    Answered(OutgoingMessage),
    Confirm(OutgoingMessage, Confirmation),
    Contents(&'static [Entry]),
    Declined,
}

impl Handling {
    #[must_use]
    pub const fn answered(markdown: String) -> Self {
        Self::Answered(OutgoingMessage::new(markdown))
    }

    fn answer(&self) -> Option<&str> {
        match self {
            Self::Answered(answer) | Self::Confirm(answer, _) => Some(answer.markdown()),
            Self::Contents(_) | Self::Declined => None,
        }
    }

    fn confirmation(self) -> Option<Confirmation> {
        match self {
            Self::Confirm(_, confirmation) => Some(confirmation),
            Self::Answered(_) | Self::Contents(_) | Self::Declined => None,
        }
    }

    const fn entries(&self) -> &'static [Entry] {
        match self {
            Self::Contents(entries) => entries,
            Self::Answered(_) | Self::Confirm(..) | Self::Declined => &[],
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
}

impl fmt::Debug for Listener {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Listener").finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub struct Commands {
    listeners: Vec<Listener>,
}

impl Commands {
    #[must_use]
    pub const fn new(listeners: Vec<Listener>) -> Self {
        Self { listeners }
    }
}

impl Actor for Commands {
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

impl Message<IncomingMessage> for Commands {
    type Reply = CommandReply;

    async fn handle(
        &mut self,
        message: IncomingMessage,
        _: &mut Context<Self, Self::Reply>,
    ) -> CommandReply {
        let matched = self
            .listeners
            .iter()
            .filter_map(|Listener(listener)| listener.hear(&message));
        let handlings = join_all(matched).await;
        let answers: Vec<&str> = handlings.iter().filter_map(Handling::answer).collect();
        if !answers.is_empty() {
            tracing::info!(
                chat_user_id = message.sender.0,
                answers = answers.len(),
                "command answered"
            );
            let message = OutgoingMessage::new(answers.join("\n\n"));
            let confirmations = handlings
                .into_iter()
                .filter_map(Handling::confirmation)
                .collect();
            return CommandReply {
                message,
                confirmations,
            };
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
        CommandReply {
            message: OutgoingMessage::new(markdown),
            confirmations: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests;
