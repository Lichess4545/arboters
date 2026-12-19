use std::convert::Infallible;

use kameo::Actor;
use kameo::actor::{ActorRef, Spawn};
use kameo::message::{Context, Message};

use crate::chat::spelling::matches;
use crate::chat::{ChatUser, Conversation, IncomingMessage, OutgoingMessage};
use crate::commands::{Handling, Listener};

use super::{Accounts, PageLink, PageLinks};

const HELP: &str = "help";
const LINK: &str = "link";
const WORDS_AFTER_LINK: [&str; 4] = ["my", "lichess", "account", "accounts"];
const DIRECT_ONLY: &str = "To link your Lichess account, send me `link` in a direct message.";
const FAILED: &str = "Something went wrong on my side. Please try again later.";
const HELP_ANSWER: &str = "- `link`, sent to me in a direct message, gives you a private link where you can see the Lichess accounts linked to you, and link more by signing in with Lichess.";

#[derive(Debug)]
pub struct LinkCommands<A> {
    links: PageLinks<A>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Link,
    Help,
}

#[derive(Debug)]
pub struct LinkCommand {
    sender: ChatUser,
    reply_to: Conversation,
    action: Action,
}

impl LinkCommand {
    fn new(message: &IncomingMessage) -> Option<Self> {
        Some(Self {
            sender: ChatUser {
                id: message.sender,
                name: message.sender_name.clone(),
            },
            reply_to: message.reply_to.clone(),
            action: parse(&message.text)?,
        })
    }
}

fn parse(text: &str) -> Option<Action> {
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    match words.split_first()? {
        (first, []) if first == HELP => Some(Action::Help),
        (first, rest) if matches(first, LINK) && rest.iter().all(|word| after_link(word)) => {
            Some(Action::Link)
        }
        _ => None,
    }
}

fn after_link(word: &str) -> bool {
    WORDS_AFTER_LINK
        .iter()
        .any(|expected| matches(word, expected))
}

fn here_is(link: &PageLink) -> String {
    format!(
        "Here is your private link to see the Lichess accounts linked to you, and to link more by signing in with Lichess: {}\nIt expires in {}. Don't share it: anyone who opens it can link accounts to you.",
        link.url,
        link.expiry()
    )
}

impl<A: Accounts> LinkCommands<A> {
    #[must_use]
    pub const fn new(links: PageLinks<A>) -> Self {
        Self { links }
    }

    pub fn listen(self) -> (ActorRef<Self>, Listener) {
        let link_commands = Self::spawn(self);
        let listener = Listener::new(
            LinkCommand::new,
            link_commands.clone().reply_recipient::<LinkCommand>(),
        );
        (link_commands, listener)
    }

    async fn answer(&self, command: LinkCommand) -> String {
        match (command.action, command.reply_to) {
            (Action::Help, _) => HELP_ANSWER.to_owned(),
            (Action::Link, Conversation::Topic { .. }) => DIRECT_ONLY.to_owned(),
            (Action::Link, Conversation::Direct { .. }) => self.link(&command.sender).await,
        }
    }

    async fn link(&self, sender: &ChatUser) -> String {
        match self.links.new_link(sender).await {
            Ok(link) => here_is(&link),
            Err(error) => {
                tracing::error!(error = %error, cause = ?std::error::Error::source(&error), user = sender.id.0, "could not open an account page");
                FAILED.to_owned()
            }
        }
    }
}

impl<A: Accounts> Actor for LinkCommands<A> {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        link_commands: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(link_commands))
    }
}

impl<A: Accounts> Message<LinkCommand> for LinkCommands<A> {
    type Reply = Handling;

    async fn handle(
        &mut self,
        command: LinkCommand,
        _: &mut Context<Self, Self::Reply>,
    ) -> Handling {
        Handling::Answered(OutgoingMessage::new(self.answer(command).await))
    }
}

#[cfg(test)]
mod tests;
