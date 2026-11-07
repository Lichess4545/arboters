mod parsing;

use std::collections::HashMap;
use std::convert::Infallible;

use kameo::Actor;
use kameo::actor::{ActorRef, Spawn};
use kameo::message::{Context, Message};
use tokio::sync::watch;

use crate::chat::spelling::Found;
use crate::chat::{ChatUserId, Conversation, IncomingMessage, MessageId, OutgoingMessage};
use crate::commands::{Handling, Listener};
use crate::game_monitor;
use crate::heltour::league::WrittenLeague;
use crate::heltour::{ActiveLeagues, League};

use super::model::{Intent, NewRegistration, Place, Registration, RegistrationId};
use super::{LeagueChannels, LeagueChannelsError};
use parsing::{Mistake, Scope, parse};

const REFUSAL: &str = "Only moderators can register channels and topics with leagues.";
const FAILURE: &str = "Something went wrong on my side. Please try again later.";
const REGISTER: &str = "register this channel for <intent> in <league>";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Help,
    Register {
        scope: Scope,
        intent: Intent,
        league: WrittenLeague,
    },
    List,
    Remove(RegistrationId),
    Mistake(Mistake),
    Refused,
}

#[derive(Debug)]
pub struct LeagueChannelCommand {
    asker: Asker,
    action: Action,
}

#[derive(Debug)]
struct Asker {
    sender: ChatUserId,
    message: MessageId,
    reply_to: Conversation,
}

impl LeagueChannelCommand {
    fn new(message: &IncomingMessage, action: Option<Action>) -> Option<Self> {
        let action = match action? {
            Action::Help if !message.role.moderates() => return None,
            _ if !message.role.moderates() => Action::Refused,
            action => action,
        };
        Some(Self {
            asker: Asker {
                sender: message.sender,
                message: message.id,
                reply_to: message.reply_to.clone(),
            },
            action,
        })
    }
}

#[derive(Debug)]
pub struct LeagueChannelCommands<C> {
    channels: C,
    active_leagues: watch::Receiver<ActiveLeagues>,
    registered_by: HashMap<MessageId, RegistrationId>,
}

impl<C: LeagueChannels> LeagueChannelCommands<C> {
    #[must_use]
    pub fn new(channels: C, active_leagues: watch::Receiver<ActiveLeagues>) -> Self {
        Self {
            channels,
            active_leagues,
            registered_by: HashMap::new(),
        }
    }

    async fn answer(
        &mut self,
        LeagueChannelCommand { asker, action }: LeagueChannelCommand,
    ) -> String {
        let outcome = match action {
            Action::Help => Ok(help()),
            Action::Register {
                scope,
                intent,
                league,
            } => self.register(&asker, scope, intent, &league).await,
            Action::List => self.list().await,
            Action::Remove(id) => self.remove(id).await,
            Action::Mistake(mistake) => Ok(explain(mistake)),
            Action::Refused => Ok(REFUSAL.to_owned()),
        };
        outcome.unwrap_or_else(|error| {
            tracing::error!(error = %error, cause = ?std::error::Error::source(&error), "league channel command failed");
            FAILURE.to_owned()
        })
    }

    async fn register(
        &mut self,
        asker: &Asker,
        scope: Scope,
        intent: Intent,
        written: &WrittenLeague,
    ) -> Result<String, LeagueChannelsError> {
        let Some(place) = place_of(&asker.reply_to, scope) else {
            return Ok("Send `register` in the channel or topic you want to register.".to_owned());
        };
        let active = self.active_leagues.borrow().clone();
        let league = match active.find(written) {
            Found::One(league) => league.tag.monitored(),
            found => return Ok(unknown_league(written, &found, &active)),
        };
        let registration = NewRegistration {
            league,
            intent,
            place,
            registered_by: asker.sender,
        };
        let description = describe(&registration.place, intent, &registration.league);
        let id = self.channels.register(registration).await?;
        let replaced = match self.registered_by.insert(asker.message, id) {
            Some(earlier) if earlier != id => {
                self.channels.remove(earlier).await?.then_some(earlier)
            }
            _ => None,
        };
        let replacement = replaced
            .map(|earlier| format!(" It replaces registration `{earlier}`."))
            .unwrap_or_default();
        Ok(format!("Registration `{id}`: {description}.{replacement}"))
    }

    async fn list(&self) -> Result<String, LeagueChannelsError> {
        let registrations = self.channels.list().await?;
        if registrations.is_empty() {
            return Ok("No channel or topic is registered with a league.".to_owned());
        }
        let lines: Vec<String> = registrations.iter().map(line).collect();
        Ok(format!("Registrations:\n{}", lines.join("\n")))
    }

    async fn remove(&self, id: RegistrationId) -> Result<String, LeagueChannelsError> {
        Ok(if self.channels.remove(id).await? {
            format!("Removed registration `{id}`.")
        } else {
            format!("There is no registration `{id}`. Use `registration list` to see the ids.")
        })
    }
}

fn place_of(conversation: &Conversation, scope: Scope) -> Option<Place> {
    let Conversation::Topic { channel, topic } = conversation else {
        return None;
    };
    Some(match scope {
        Scope::Channel => Place::Channel(channel.clone()),
        Scope::Topic => Place::Topic {
            channel: channel.clone(),
            topic: topic.clone(),
        },
    })
}

fn unknown_league(
    written: &WrittenLeague,
    found: &Found<&League>,
    active: &ActiveLeagues,
) -> String {
    match found {
        Found::Several(leagues) => format!(
            "`{written}` could be {}. Write its tag.",
            tags(leagues.iter().copied()).join(" or ")
        ),
        Found::One(_) | Found::Nothing if active.leagues.is_empty() => {
            format!("`{written}` is not an active league. No league is active right now.")
        }
        Found::One(_) | Found::Nothing => format!(
            "`{written}` is not an active league. The active leagues are {}.",
            tags(active.leagues.iter()).join(", ")
        ),
    }
}

fn tags<'a>(leagues: impl Iterator<Item = &'a League>) -> Vec<String> {
    leagues.map(|league| format!("`{}`", league.tag)).collect()
}

const fn intent_name(intent: Intent) -> &'static str {
    match intent {
        Intent::Games => "games",
        Intent::Scheduling => "scheduling",
    }
}

fn place_link(place: &Place) -> String {
    match place {
        Place::Channel(channel) => format!("#**{}**", channel.as_str()),
        Place::Topic { channel, topic } => format!("#**{}>{}**", channel.as_str(), topic.as_str()),
    }
}

fn describe(place: &Place, intent: Intent, league: &game_monitor::League) -> String {
    format!(
        "{} for {} in {}",
        place_link(place),
        intent_name(intent),
        league.key
    )
}

fn line(registration: &Registration) -> String {
    format!(
        "- `{}`: {}",
        registration.id,
        describe(
            &registration.place,
            registration.intent,
            &registration.league
        )
    )
}

fn help() -> String {
    format!(
        "As a moderator, you can also register a channel or a topic with a league:\n\
         - `{REGISTER}` registers the channel where you send it.\n\
         - `register this topic for <intent> in <league>` registers only the topic where you send it. A topic's registration replaces its channel's for that intent.\n\
         - `registration list` lists the registrations and their ids.\n\
         - `registration remove <id>` removes a registration.\n\
         \n\
         `<intent>` is `scheduling`, where I read players' messages as the times of their games, or `games`, where the league's games are announced."
    )
}

fn explain(mistake: Mistake) -> String {
    match mistake {
        Mistake::Register => format!(
            "Write it as `{REGISTER}`, or `register this topic for <intent> in <league>`. `<intent>` is `scheduling` or `games`."
        ),
        Mistake::Registration => {
            "Use `registration list`, or `registration remove <id>`.".to_owned()
        }
        Mistake::Id => {
            "A registration id is a number. Use `registration list` to see the ids.".to_owned()
        }
    }
}

impl<C: LeagueChannels> LeagueChannelCommands<C> {
    pub fn listen(self) -> (ActorRef<Self>, Listener) {
        let league_channel_commands = Self::spawn(self);
        let listener = Listener::new(
            |message: &IncomingMessage| LeagueChannelCommand::new(message, parse(&message.text)),
            league_channel_commands
                .clone()
                .reply_recipient::<LeagueChannelCommand>(),
        );
        (league_channel_commands, listener)
    }
}

impl<C: LeagueChannels> Actor for LeagueChannelCommands<C> {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        league_channel_commands: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(league_channel_commands))
    }
}

impl<C: LeagueChannels> Message<LeagueChannelCommand> for LeagueChannelCommands<C> {
    type Reply = Handling;

    async fn handle(
        &mut self,
        command: LeagueChannelCommand,
        _: &mut Context<Self, Self::Reply>,
    ) -> Handling {
        Handling::Answered(OutgoingMessage::new(self.answer(command).await))
    }
}

#[cfg(test)]
mod tests;
