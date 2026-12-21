use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::message::{Context, Message};
use time::OffsetDateTime;
use tokio::sync::watch;

use crate::chat::spelling::matches;
use crate::chat::{
    ChannelName, ChatUserId, CommandText, Conversation, IncomingMessage, Messenger,
    OutgoingMessage, Overhear, OverheardMessage, Role, TopicName,
};
use crate::commands::{Entry, Handling, Help, Listener, Section, asked_for_help};
use crate::heltour::{ActiveLeagues, League};
use crate::league_channels::{Intent, LeagueChannels};
use crate::telemetry::{actor_name, cause_of};

use super::date_time::{self, Reading, Window};
use super::league_choice;
use super::players::{self, LeagueRounds, Match, Search};
use super::replies::{self, Asked};
use super::words::words_of;
use super::{
    GameScheduled, InboxUnavailable, Pairing, PlayersOf, Round, Rounds, Scheduled, metrics,
};

const COMMANDS: [&str; 2] = ["schedule", "reschedule"];
const HELP_PAGES: [(&str, ()); 2] = [("schedule", ()), ("reschedule", ())];
const CONTENTS: [Entry; 1] = [Entry {
    section: Section::Everyone,
    command: "schedule",
    summary: "schedule your game",
}];

#[derive(Debug)]
pub struct Scheduler<C, R, P, M> {
    channels: C,
    rounds: R,
    players: P,
    messenger: M,
    active_leagues: watch::Receiver<ActiveLeagues>,
    scheduled: Recipient<GameScheduled>,
}

#[derive(Debug)]
enum Action {
    Help(Help<()>),
    Schedule(Vec<String>),
}

#[derive(Debug)]
pub struct ScheduleCommand {
    sender: ChatUserId,
    role: Role,
    reply_to: Conversation,
    text: CommandText,
    action: Action,
}

impl ScheduleCommand {
    fn new(message: &IncomingMessage, action: Option<Action>) -> Option<Self> {
        Some(Self {
            sender: message.sender,
            role: message.role,
            reply_to: message.reply_to.clone(),
            text: message.text.clone(),
            action: action?,
        })
    }
}

#[derive(Debug)]
struct Attempt<'a> {
    asked: Asked,
    speaker: ChatUserId,
    place: Option<(&'a ChannelName, &'a TopicName)>,
    text: &'a str,
    words: Vec<String>,
}

impl<C: LeagueChannels, R: Rounds, P: PlayersOf, M: Messenger> Scheduler<C, R, P, M> {
    #[must_use]
    pub const fn new(
        channels: C,
        rounds: R,
        players: P,
        messenger: M,
        active_leagues: watch::Receiver<ActiveLeagues>,
        scheduled: Recipient<GameScheduled>,
    ) -> Self {
        Self {
            channels,
            rounds,
            players,
            messenger,
            active_leagues,
            scheduled,
        }
    }

    async fn answer(&self, command: ScheduleCommand) -> Handling {
        let words = match command.action {
            Action::Help(Help::Contents) => return Handling::Contents(&CONTENTS),
            Action::Help(Help::Page(())) => {
                return Handling::answered(replies::help(
                    &self.active_leagues.borrow().example(),
                    command.role,
                ));
            }
            Action::Schedule(words) => words,
        };
        let place = match &command.reply_to {
            Conversation::Topic { channel, topic } => Some((channel, topic)),
            Conversation::Direct { .. } => None,
        };
        let attempt = Attempt {
            asked: Asked::Directly,
            speaker: command.sender,
            place,
            text: &command.text,
            words,
        };
        let active = self.active_leagues.borrow().clone();
        let Some((leagues, rest)) = self.leagues_for(&attempt, &active).await else {
            return Handling::answered(replies::FAILURE.to_owned());
        };
        if leagues.is_empty() {
            return Handling::answered(replies::which_league(
                &active.leagues,
                attempt.asked,
                &rest,
            ));
        }
        self.schedule(&attempt, &leagues, &rest)
            .await
            .map_or(Handling::Declined, Handling::answered)
    }

    async fn overhear(&self, message: &OverheardMessage) -> Option<String> {
        if !could_name_a_time(&message.text) {
            return None;
        }
        let words = words_of(&message.text);
        let words = match words.split_first() {
            Some((command, rest)) if is_command(command) => rest.to_vec(),
            _ => words,
        };
        let attempt = Attempt {
            asked: Asked::Overheard,
            speaker: message.sender,
            place: Some((&message.channel, &message.topic)),
            text: &message.text,
            words,
        };
        let active = self.active_leagues.borrow().clone();
        let (leagues, rest) = self.leagues_for(&attempt, &active).await?;
        if leagues.is_empty() {
            return None;
        }
        self.schedule(&attempt, &leagues, &rest).await
    }

    async fn leagues_for<'a>(
        &self,
        attempt: &Attempt<'_>,
        active: &'a ActiveLeagues,
    ) -> Option<(Vec<&'a League>, Vec<String>)> {
        let registered = match attempt.place {
            Some((channel, topic)) => self.registered_at(channel, topic, active).await?,
            None => Vec::new(),
        };
        if attempt.asked == Asked::Overheard && registered.is_empty() {
            return Some((Vec::new(), attempt.words.clone()));
        }
        if let Some(named) = league_choice::named_in(&attempt.words, active) {
            return Some((named.leagues, named.rest));
        }
        if !registered.is_empty() {
            return Some((registered, attempt.words.clone()));
        }
        let by_name = attempt
            .place
            .map(|(channel, topic)| league_choice::named_by(channel, topic, active))
            .unwrap_or_default();
        Some((by_name, attempt.words.clone()))
    }

    async fn registered_at<'a>(
        &self,
        channel: &ChannelName,
        topic: &TopicName,
        active: &'a ActiveLeagues,
    ) -> Option<Vec<&'a League>> {
        match self
            .channels
            .leagues_at(channel, topic, Intent::Scheduling)
            .await
        {
            Ok(registered) => Some(
                active
                    .leagues
                    .iter()
                    .filter(|league| registered.contains(&league.tag.monitored()))
                    .collect(),
            ),
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), "could not look up the leagues registered for scheduling");
                None
            }
        }
    }

    async fn schedule(
        &self,
        attempt: &Attempt<'_>,
        leagues: &[&League],
        rest: &[String],
    ) -> Option<String> {
        let now = OffsetDateTime::now_utc();
        let Some(rounds) = self.current_rounds(leagues, now).await else {
            return directly(attempt, replies::UNREADABLE_PAIRINGS.to_owned());
        };
        match players::search(rest, &rounds) {
            Search::One(found) => self.schedule_found(attempt, found, rest, now).await,
            Search::Several(found) => {
                let first = found.first().copied()?;
                (attempt.asked == Asked::Directly || reads_a_time(rest, first, now))
                    .then(|| replies::several_pairings(&found, attempt.asked, rest))
            }
            Search::Unpaired => {
                let others = players::without_players(rest, players::plays_in_any(&rounds));
                (attempt.asked == Asked::Directly || reads_a_time_in_any(&others, &rounds, now))
                    .then(|| replies::missing_pairing(leagues, attempt.asked))
            }
            Search::OnePlayer => {
                directly(attempt, replies::missing_pairing(leagues, attempt.asked))
            }
            Search::NoPlayer => self.schedule_own(attempt, &rounds, rest, now).await,
        }
    }

    async fn schedule_own(
        &self,
        attempt: &Attempt<'_>,
        rounds: &[LeagueRounds<'_>],
        rest: &[String],
        now: OffsetDateTime,
    ) -> Option<String> {
        let leagues: Vec<&League> = rounds.iter().map(|league| league.league).collect();
        let time: Vec<&str> = rest.iter().map(String::as_str).collect();
        if !reads_a_time_in_any(&time, rounds, now) {
            return directly(attempt, replies::missing_pairing(&leagues, attempt.asked));
        }
        match leagues.as_slice() {
            [league] => {
                self.schedule_pairing_of_speaker(attempt, league, rounds, rest, now)
                    .await
            }
            _ => Some(replies::several_leagues(&leagues, attempt.asked, rest)),
        }
    }

    async fn schedule_pairing_of_speaker(
        &self,
        attempt: &Attempt<'_>,
        league: &League,
        rounds: &[LeagueRounds<'_>],
        rest: &[String],
        now: OffsetDateTime,
    ) -> Option<String> {
        let player = match self
            .players
            .player(attempt.speaker, &league.tag.monitored())
            .await
        {
            Ok(Some(player)) => player,
            Ok(None) => return Some(replies::no_account(league, attempt.asked)),
            Err(error) => {
                tracing::error!(error = %error, cause = ?std::error::Error::source(&error), league = %league.tag, "could not look up the Lichess account of the sender");
                return Some(replies::FAILURE.to_owned());
            }
        };
        match players::pairings_of(&player, rounds).as_slice() {
            [found] => self.schedule_found(attempt, *found, rest, now).await,
            [] => Some(replies::no_own_pairing(&player, league)),
            found => Some(replies::several_pairings(found, attempt.asked, rest)),
        }
    }

    async fn current_rounds<'a>(
        &self,
        leagues: &[&'a League],
        now: OffsetDateTime,
    ) -> Option<Vec<LeagueRounds<'a>>> {
        let mut rounds = Vec::new();
        for league in leagues {
            let monitored = league.tag.monitored();
            match self.rounds.current(&monitored, now).await {
                Ok(current) => rounds.push(LeagueRounds {
                    league,
                    rounds: current,
                }),
                Err(error) => {
                    tracing::warn!(error = %error, error.cause = cause_of(&error), league_source = %monitored.source, league_key = %monitored.key, "could not read the current rounds");
                    return None;
                }
            }
        }
        Some(rounds)
    }

    async fn schedule_found(
        &self,
        attempt: &Attempt<'_>,
        found: Match<'_>,
        rest: &[String],
        now: OffsetDateTime,
    ) -> Option<String> {
        let Some(window) = window_of(found.round) else {
            return directly(attempt, replies::round_without_dates(found));
        };
        let time = players::without_players(rest, players::plays_in(found.pairing));
        let reading = date_time::read(&time, window, now);
        metrics::time_read(attempt.asked, reading.as_ref());
        match reading {
            None => directly(
                attempt,
                replies::unreadable_time(found, window, attempt.asked),
            ),
            Some(Reading::Outside(at)) => {
                Some(replies::outside_round(found, window, at, attempt.text))
            }
            Some(Reading::Within(_)) if !may_schedule(attempt.speaker, found.pairing) => {
                Some(replies::NOT_ALLOWED.to_owned())
            }
            Some(Reading::Within(at)) => Some(self.update(attempt, found, at).await),
        }
    }

    async fn update(&self, attempt: &Attempt<'_>, found: Match<'_>, at: OffsetDateTime) -> String {
        let league = found.league.tag.monitored();
        match self.rounds.schedule(&league, found.pairing, at).await {
            Ok(Scheduled::As(pairing)) => {
                metrics::scheduled(&league);
                tracing::info!(league_source = %league.source, league_key = %league.key, white = %pairing.white, black = %pairing.black, scheduled_at = %at, "game scheduled");
                let reply = replies::scheduled(&pairing, found.league, at, attempt.text);
                self.announce(GameScheduled {
                    league,
                    pairing,
                    at,
                })
                .await;
                reply
            }
            Ok(Scheduled::Refused(refusal)) => {
                metrics::schedule_refused(&league);
                tracing::info!(league_source = %league.source, league_key = %league.key, ?refusal, "the league declined the schedule");
                replies::refused(refusal, found.league, attempt.asked)
            }
            Err(error) => {
                metrics::schedule_failed(&league);
                tracing::warn!(error = %error, error.cause = cause_of(&error), league_source = %league.source, league_key = %league.key, "could not schedule the game");
                replies::NOT_UPDATED.to_owned()
            }
        }
    }

    async fn announce(&self, scheduled: GameScheduled) {
        if let Err(error) = self.scheduled.tell(scheduled).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), "could not announce a scheduled game");
        }
    }
}

fn parse(text: &str) -> Option<Action> {
    if let Some(help) = asked_for_help(text, HELP_PAGES) {
        return Some(Action::Help(help));
    }
    let words = words_of(text);
    let (command, words) = words.split_first()?;
    is_command(command).then(|| Action::Schedule(words.to_vec()))
}

fn is_command(word: &str) -> bool {
    let word = word.to_lowercase();
    COMMANDS.iter().any(|command| matches(&word, command))
}

fn could_name_a_time(text: &str) -> bool {
    text.chars().any(|c| c.is_ascii_digit())
}

fn directly(attempt: &Attempt<'_>, reply: String) -> Option<String> {
    (attempt.asked == Asked::Directly).then_some(reply)
}

const fn may_schedule(_speaker: ChatUserId, _pairing: &Pairing) -> bool {
    true
}

fn window_of(round: &Round) -> Option<Window> {
    Some(Window {
        starts: round.starts?,
        ends: round.ends?,
    })
}

fn reads_a_time(rest: &[String], found: Match<'_>, now: OffsetDateTime) -> bool {
    let time = players::without_players(rest, players::plays_in(found.pairing));
    window_of(found.round).is_some_and(|window| date_time::read(&time, window, now).is_some())
}

fn reads_a_time_in_any(time: &[&str], rounds: &[LeagueRounds<'_>], now: OffsetDateTime) -> bool {
    rounds
        .iter()
        .flat_map(|league| &league.rounds)
        .filter_map(window_of)
        .any(|window| date_time::read(time, window, now).is_some())
}

impl<C: LeagueChannels, R: Rounds, P: PlayersOf, M: Messenger> Scheduler<C, R, P, M> {
    #[must_use]
    pub fn listener(scheduler: ActorRef<Self>) -> Listener {
        Listener::new(
            |message: &IncomingMessage| ScheduleCommand::new(message, parse(&message.text)),
            scheduler.reply_recipient::<ScheduleCommand>(),
        )
    }
}

impl<C: LeagueChannels, R: Rounds, P: PlayersOf, M: Messenger> Actor for Scheduler<C, R, P, M> {
    type Args = (Self, Recipient<Overhear>);
    type Error = InboxUnavailable;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    async fn on_start(
        (scheduler, inbox): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        inbox
            .tell(Overhear(actor_ref.recipient::<OverheardMessage>()))
            .await?;
        Ok(scheduler)
    }
}

impl<C: LeagueChannels, R: Rounds, P: PlayersOf, M: Messenger> Message<ScheduleCommand>
    for Scheduler<C, R, P, M>
{
    type Reply = Handling;

    async fn handle(
        &mut self,
        command: ScheduleCommand,
        _: &mut Context<Self, Self::Reply>,
    ) -> Handling {
        self.answer(command).await
    }
}

impl<C: LeagueChannels, R: Rounds, P: PlayersOf, M: Messenger> Message<OverheardMessage>
    for Scheduler<C, R, P, M>
{
    type Reply = ();

    async fn handle(&mut self, message: OverheardMessage, _: &mut Context<Self, Self::Reply>) {
        let Some(reply) = self.overhear(&message).await else {
            return;
        };
        let topic = Conversation::Topic {
            channel: message.channel,
            topic: message.topic,
        };
        if let Err(error) = self
            .messenger
            .send(&topic, &OutgoingMessage::new(reply))
            .await
        {
            tracing::warn!(error = %error, error.cause = cause_of(&error), "could not answer a scheduling message");
        }
    }
}

#[cfg(test)]
mod tests;
