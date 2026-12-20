use crate::commands::asked_for_help;
use crate::heltour::league::WrittenLeague;

use super::super::model::{Intent, RegistrationId};
use super::Action;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Channel,
    Topic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mistake {
    Register,
    Registration,
    Id,
}

const HELP_PAGES: [(&str, ()); 2] = [("register", ()), ("registration", ())];

pub fn parse(text: &str) -> Option<Action> {
    if let Some(help) = asked_for_help(text, HELP_PAGES) {
        return Some(Action::Help(help));
    }
    let lowered = text.to_lowercase();
    let words: Vec<&str> = lowered.split_whitespace().collect();
    match words.as_slice() {
        ["register", rest @ ..] => Some(register(rest).unwrap_or_else(Action::Mistake)),
        ["registration" | "registrations", rest @ ..] => {
            Some(registration(rest).unwrap_or_else(Action::Mistake))
        }
        _ => None,
    }
}

fn register(words: &[&str]) -> Result<Action, Mistake> {
    let words = words.strip_prefix(&["this"]).unwrap_or(words);
    let [scope, "for", intent, "in", league @ ..] = words else {
        return Err(Mistake::Register);
    };
    Ok(Action::Register {
        scope: scope_of(scope).ok_or(Mistake::Register)?,
        intent: intent_of(intent).ok_or(Mistake::Register)?,
        league: WrittenLeague::try_new(league.join(" ")).map_err(|_| Mistake::Register)?,
    })
}

fn scope_of(word: &str) -> Option<Scope> {
    match word {
        "channel" => Some(Scope::Channel),
        "topic" => Some(Scope::Topic),
        _ => None,
    }
}

fn intent_of(word: &str) -> Option<Intent> {
    match word {
        "games" => Some(Intent::Games),
        "scheduling" => Some(Intent::Scheduling),
        _ => None,
    }
}

fn registration(words: &[&str]) -> Result<Action, Mistake> {
    match words {
        [] | ["list"] => Ok(Action::List),
        ["remove", id] => id
            .trim_start_matches('#')
            .parse()
            .map(|id| Action::Remove(RegistrationId(id)))
            .map_err(|_| Mistake::Id),
        _ => Err(Mistake::Registration),
    }
}

#[cfg(test)]
mod tests;
