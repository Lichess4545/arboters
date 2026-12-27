use time::OffsetDateTime;

use crate::chat::{Role, global_time, silent_mention};
use crate::heltour::League;
use crate::lichess;

use super::date_time::Window;
use super::players::Match;
use super::{Pairing, Refusal};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asked {
    Directly,
    Overheard,
}

impl Asked {
    const fn command(self) -> &'static str {
        match self {
            Self::Directly => "schedule ",
            Self::Overheard => "",
        }
    }
}

pub const FAILURE: &str = "Something went wrong on my side. Please try again later.";
pub const NOT_ALLOWED: &str = "Only the players of a game or a moderator can schedule it.";
pub const NOT_UPDATED: &str = "Sorry, I couldn't update the schedule. Try again later, or ask a moderator to make the update by hand.";
pub const UNREADABLE_PAIRINGS: &str =
    "Sorry, I couldn't read the pairings from heltour. Try again later.";

pub fn quoted(text: &str) -> String {
    text.lines()
        .map(|line| format!("> {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn game(pairing: &Pairing) -> String {
    format!(
        "{} vs {}",
        silent_mention(&pairing.white),
        silent_mention(&pairing.black)
    )
}

fn names(leagues: &[&League]) -> String {
    leagues
        .iter()
        .map(|league| format!("**{}**", league.name))
        .collect::<Vec<_>>()
        .join(" or ")
}

fn tags(leagues: &[League]) -> String {
    leagues
        .iter()
        .map(|league| format!("`{}`", league.tag))
        .collect::<Vec<_>>()
        .join(", ")
}

fn tries(asked: Asked, rest: &[String], leagues: &[&League]) -> String {
    leagues
        .iter()
        .map(|league| format!("`{}{} in {}`", asked.command(), rest.join(" "), league.tag))
        .collect::<Vec<_>>()
        .join(" or ")
}

pub fn scheduled(pairing: &Pairing, league: &League, at: OffsetDateTime, text: &str) -> String {
    format!(
        "{} (_white pieces_) vs {} (_black pieces_) in **{}** is scheduled for {}. I read the time from:\n{}",
        silent_mention(&pairing.white),
        silent_mention(&pairing.black),
        league.name,
        global_time(at),
        quoted(text)
    )
}

pub fn outside_round(found: Match<'_>, window: Window, at: OffsetDateTime, text: &str) -> String {
    format!(
        "{} in **{}** is to be played between {} and {}, and {} is outside the round, so I did not schedule it. I read the time from:\n{}",
        game(found.pairing),
        found.league.name,
        global_time(window.starts),
        global_time(window.ends),
        global_time(at),
        quoted(text)
    )
}

pub fn unreadable_time(found: Match<'_>, window: Window, asked: Asked) -> String {
    let example = window
        .starts
        .date()
        .next_day()
        .unwrap_or_else(|| window.starts.date());
    format!(
        "I found {} in **{}**, but I couldn't read a date and time. Write the time in UTC, like `{}{} v {} wed 18:00` or `{}{} v {} {example} 18:00`.",
        game(found.pairing),
        found.league.name,
        asked.command(),
        found.pairing.white,
        found.pairing.black,
        asked.command(),
        found.pairing.white,
        found.pairing.black,
    )
}

pub fn round_without_dates(found: Match<'_>) -> String {
    format!(
        "The round of {} in **{}** has no start and end in heltour, so I can't check a time against it. Please ask a moderator.",
        game(found.pairing),
        found.league.name
    )
}

pub fn missing_pairing(leagues: &[&League], asked: Asked) -> String {
    format!(
        "I couldn't find your pairing in {}. Name both players by their Lichess usernames, like `{}<white> v <black> wed 18:00`.",
        names(leagues),
        asked.command()
    )
}

pub fn several_leagues(leagues: &[&League], asked: Asked, rest: &[String]) -> String {
    format!(
        "I can't tell whether this is for {}. Try {}.",
        names(leagues),
        tries(asked, rest, leagues)
    )
}

pub fn no_account(league: &League, asked: Asked) -> String {
    format!(
        "I don't know which Lichess account you play **{}** with, so I can't find your pairing. Send me `link` in a direct message to link your account, or name both players, like `{}<white> v <black> wed 18:00`.",
        league.name,
        asked.command()
    )
}

pub fn no_own_pairing(player: &lichess::UserId, league: &League) -> String {
    format!(
        "{player}, the Lichess account you play **{}** with, has no pairing in the current round.",
        league.name
    )
}

pub fn several_pairings(found: &[Match<'_>], asked: Asked, rest: &[String]) -> String {
    let leagues: Vec<&League> = found.iter().fold(Vec::new(), |mut leagues, found| {
        if !leagues.contains(&found.league) {
            leagues.push(found.league);
        }
        leagues
    });
    if let [league] = leagues.as_slice() {
        let games: Vec<String> = found.iter().map(|found| game(found.pairing)).collect();
        return format!(
            "That names more than one pairing in **{}**: {}. Please schedule one game per message.",
            league.name,
            games.join(", ")
        );
    }
    format!(
        "Those players are paired in more than one league. Try {}.",
        tries(asked, rest, &leagues)
    )
}

pub fn which_league(active: &[League], asked: Asked, rest: &[String]) -> String {
    if active.is_empty() {
        return "No league is active right now, so there is nothing to schedule.".to_owned();
    }
    let leagues: Vec<&League> = active.iter().collect();
    format!(
        "I can't tell which league this is for. The active leagues are {}. Try {}.",
        tags(active),
        tries(asked, rest, &leagues)
    )
}

pub fn refused(refusal: Refusal, league: &League, asked: Asked) -> String {
    match refusal {
        Refusal::NoPairing => missing_pairing(&[league], asked),
        Refusal::NoCurrentRound => format!(
            "There is currently no active round in **{}**. If this is a mistake, contact a moderator.",
            league.name
        ),
        Refusal::Ambiguous => {
            "The pairing you are trying to schedule is ambiguous. Please contact a moderator."
                .to_owned()
        }
    }
}

pub fn help(league: &str, role: Role) -> String {
    let registering = if role.moderates() {
        "Register a channel with `register this channel for scheduling in <league>`, or one topic with `register this topic for scheduling in <league>`. See `help register`."
    } else {
        "Moderators register channels and topics for a league's scheduling. Ask one to register yours."
    };
    format!(
        "**Scheduling**\n\
         Tell the league when your game will be played.\n\
         - `schedule <white> v <black> <date> <time> in <league>` schedules your game, like `schedule alice v bob wed 18:00 in {league}` or `schedule alice v bob nov 18 18:00 in {league}`.\n\
         - `schedule <date> <time> in <league>` schedules your own game, played with the Lichess account you linked with `link`, like `schedule wed 18:00 in {league}`.\n\
         - `<white> v <black> <date> <time>`, or `<date> <time>` for your own game, written in a channel or topic registered for a league's scheduling, schedules it without mentioning me, like `alice v bob wed 18:00` or `wed 18:00`.\n\
         \n\
         Write the players' Lichess usernames, and the time in UTC. Scheduling a game again moves it to the new time, and `reschedule` works like `schedule`. In a registered channel or topic, or one whose name names the league, you can leave out `in <league>`.\n\
         {registering}"
    )
}

#[cfg(test)]
mod tests;
