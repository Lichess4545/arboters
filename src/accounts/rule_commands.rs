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
use crate::heltour::league::WrittenLeague;
use crate::heltour::{ActiveLeagues, League};
use crate::lichess::Clock;
use crate::telemetry::{actor_name, cause_of};

use super::{Accounts, AccountsError, LeagueRules, Rule, Rules, Sharing, Unlinking};
use parsing::parse;

const REFUSAL: &str = "Only moderators can set league rules.";
const FAILURE: &str = "Something went wrong on my side. Please try again later.";
const MISTAKE: &str = "Write it as `league <league> accounts shared`, `league <league> accounts separate`, `league <league> unlinking allowed`, `league <league> unlinking forbidden`, or `league rules`.";
const NO_LEAGUES: &str = "No league is active right now.";
const LEAGUES_HELP: &str = "**Leagues**\n\
     See the active leagues and how players link their Lichess accounts in them.\n\
     - `leagues` lists each league with its name, tag, time control, account rule, and unlinking rule.";
const CONTENTS: [Entry; 2] = [
    Entry {
        section: Section::Everyone,
        command: "leagues",
        summary: "list the leagues",
    },
    Entry {
        section: Section::Moderators,
        command: "league",
        summary: "set how players link accounts in a league",
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Leagues,
    Rules,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Help(Help<Page>),
    Leagues,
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
            Action::Help(Help::Page(Page::Rules)) if !message.role.moderates() => {
                Action::Help(Help::Contents)
            }
            action @ (Action::Help(_) | Action::Leagues) => action,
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
            Action::Help(Help::Page(Page::Leagues)) => Ok(LEAGUES_HELP.to_owned()),
            Action::Help(Help::Page(Page::Rules)) => {
                Ok(help(&self.active_leagues.borrow().example()))
            }
            Action::Leagues => self.leagues().await,
            Action::Set { league, rule } => self.set(&league, rule).await,
            Action::List => self.list().await,
            Action::Mistake => Ok(MISTAKE.to_owned()),
            Action::Refused => Ok(REFUSAL.to_owned()),
        };
        Handling::answered(outcome.unwrap_or_else(|error| {
            tracing::error!(error = %error, error.cause = cause_of(&error), "league rule command failed");
            FAILURE.to_owned()
        }))
    }

    async fn leagues(&self) -> Result<String, AccountsError> {
        let active = self.active_leagues.borrow().clone();
        if active.leagues.is_empty() {
            return Ok(NO_LEAGUES.to_owned());
        }
        let rules = self.accounts.rules().await?;
        let lines: Vec<String> = active
            .leagues
            .iter()
            .map(|league| league_line(league, rules.of(&league.tag.monitored())))
            .collect();
        Ok(format!("**Leagues**\n{}", lines.join("\n")))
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

fn league_line(league: &League, rules: Rules) -> String {
    let details: Vec<String> = league
        .time_control
        .map(time_control)
        .into_iter()
        .chain([
            format!("{} account", sharing_name(rules.accounts)),
            format!("unlinking {}", unlinking_name(rules.unlinking)),
        ])
        .collect();
    format!(
        "- **{}** `{}`, {}",
        league.name,
        league.tag,
        details.join(", ")
    )
}

fn time_control(clock: Clock) -> String {
    format!("{}+{}", clock.initial_seconds / 60, clock.increment_seconds)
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

    fn name() -> &'static str {
        actor_name::<Self>()
    }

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
