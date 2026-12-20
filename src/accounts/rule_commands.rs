mod parsing;

use std::convert::Infallible;

use kameo::Actor;
use kameo::actor::{ActorRef, Spawn};
use kameo::message::{Context, Message};
use tokio::sync::watch;

use crate::chat::IncomingMessage;
use crate::chat::spelling::Found;
use crate::commands::{Entry, Handling, Help, Listener, Section};
use crate::game_monitor;
use crate::heltour::ActiveLeagues;
use crate::heltour::league::WrittenLeague;

use super::{Accounts, AccountsError, LeagueRules, Rule, Rules, Sharing, Unlinking};
use parsing::parse;

const REFUSAL: &str = "Only moderators can set league rules.";
const FAILURE: &str = "Something went wrong on my side. Please try again later.";
const MISTAKE: &str = "Write it as `league <league> accounts shared`, `league <league> accounts separate`, `league <league> unlinking allowed`, `league <league> unlinking forbidden`, or `league rules`.";
const CONTENTS: [Entry; 1] = [Entry {
    section: Section::Moderators,
    command: "league",
    summary: "set how players link accounts in a league",
}];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Help(Help<()>),
    Set { league: WrittenLeague, rule: Rule },
    List,
    Mistake,
    Refused,
}

#[derive(Debug)]
pub struct RuleCommand(Action);

impl RuleCommand {
    fn new(message: &IncomingMessage, action: Option<Action>) -> Option<Self> {
        Some(Self(match action? {
            Action::Help(_) if !message.role.moderates() => return None,
            _ if !message.role.moderates() => Action::Refused,
            action => action,
        }))
    }
}

#[derive(Debug)]
pub struct RuleCommands<A> {
    accounts: A,
    active_leagues: watch::Receiver<ActiveLeagues>,
}

impl<A: Accounts> RuleCommands<A> {
    #[must_use]
    pub const fn new(accounts: A, active_leagues: watch::Receiver<ActiveLeagues>) -> Self {
        Self {
            accounts,
            active_leagues,
        }
    }

    pub fn listen(self) -> (ActorRef<Self>, Listener) {
        let rule_commands = Self::spawn(self);
        let listener = Listener::new(
            |message: &IncomingMessage| RuleCommand::new(message, parse(&message.text)),
            rule_commands.clone().reply_recipient::<RuleCommand>(),
        );
        (rule_commands, listener)
    }

    async fn answer(&self, RuleCommand(action): RuleCommand) -> Handling {
        let outcome = match action {
            Action::Help(Help::Contents) => return Handling::Contents(&CONTENTS),
            Action::Help(Help::Page(())) => Ok(help(&self.active_leagues.borrow().example())),
            Action::Set { league, rule } => self.set(&league, rule).await,
            Action::List => self.list().await,
            Action::Mistake => Ok(MISTAKE.to_owned()),
            Action::Refused => Ok(REFUSAL.to_owned()),
        };
        Handling::answered(outcome.unwrap_or_else(|error| {
            tracing::error!(error = %error, cause = ?std::error::Error::source(&error), "league rule command failed");
            FAILURE.to_owned()
        }))
    }

    async fn set(&self, written: &WrittenLeague, rule: Rule) -> Result<String, AccountsError> {
        let active = self.active_leagues.borrow().clone();
        let league = match active.find(written) {
            Found::One(league) => league.tag.monitored(),
            found => return Ok(active.not_found(written, &found)),
        };
        let rules = self.accounts.set_rule(&league, rule).await?;
        Ok(format!("{}.", in_effect(&league, rules)))
    }

    async fn list(&self) -> Result<String, AccountsError> {
        let LeagueRules(rules) = self.accounts.rules().await?;
        let defaults = describe(Rules::default());
        if rules.is_empty() {
            return Ok(format!(
                "No league has rules of its own, so in every league {defaults}."
            ));
        }
        let lines: Vec<String> = rules
            .iter()
            .map(|(league, rules)| format!("- {}", in_effect(league, *rules)))
            .collect();
        Ok(format!(
            "League rules:\n{}\n\nIn every other league, {defaults}.",
            lines.join("\n")
        ))
    }
}

fn help(league: &str) -> String {
    format!(
        "**League rules**\n\
         Set how players link their Lichess accounts in a league.\n\
         - `league <league> accounts shared` makes players play the league with the one Lichess account they share across leagues, like `league {league} accounts shared`.\n\
         - `league <league> accounts separate` lets players link a separate Lichess account for the league, like `league {league} accounts separate`.\n\
         - `league <league> unlinking allowed` lets players unlink their account, and `league <league> unlinking forbidden` stops them again, like `league {league} unlinking allowed`.\n\
         - `league rules` lists the leagues with rules of their own.\n\
         \n\
         Leagues share accounts and forbid unlinking unless set otherwise."
    )
}

fn in_effect(league: &game_monitor::League, rules: Rules) -> String {
    format!("In `{}`, {}", league.key, describe(rules))
}

fn describe(rules: Rules) -> String {
    format!(
        "accounts are `{}` and unlinking is `{}`",
        sharing_name(rules.accounts),
        unlinking_name(rules.unlinking)
    )
}

const fn sharing_name(sharing: Sharing) -> &'static str {
    match sharing {
        Sharing::Shared => "shared",
        Sharing::Separate => "separate",
    }
}

const fn unlinking_name(unlinking: Unlinking) -> &'static str {
    match unlinking {
        Unlinking::Allowed => "allowed",
        Unlinking::Forbidden => "forbidden",
    }
}

impl<A: Accounts> Actor for RuleCommands<A> {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        rule_commands: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(rule_commands))
    }
}

impl<A: Accounts> Message<RuleCommand> for RuleCommands<A> {
    type Reply = Handling;

    async fn handle(
        &mut self,
        command: RuleCommand,
        _: &mut Context<Self, Self::Reply>,
    ) -> Handling {
        self.answer(command).await
    }
}

#[cfg(test)]
mod tests;
