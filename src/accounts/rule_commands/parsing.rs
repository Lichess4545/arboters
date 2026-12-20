use crate::chat::spelling::matches;
use crate::commands::asked_for_help;
use crate::heltour::league::WrittenLeague;

use super::super::{Rule, Sharing, Unlinking};
use super::{Action, Page};

const RULES: &str = "rules";
const ACCOUNTS: [&str; 2] = ["accounts", "account"];
const UNLINKING: &str = "unlinking";
const VERBS: [&str; 2] = ["is", "are"];

pub fn parse(text: &str) -> Option<Action> {
    if let Some(help) = asked_for_help(text, [("leagues", Page::Leagues), ("league", Page::Rules)])
    {
        return Some(Action::Help(help));
    }
    let lowered = text.to_lowercase();
    let words: Vec<&str> = lowered.split_whitespace().collect();
    match words.as_slice() {
        ["leagues"] => Some(Action::Leagues),
        ["league", rest @ ..] => Some(league(rest).unwrap_or(Action::Mistake)),
        _ => None,
    }
}

fn league(words: &[&str]) -> Option<Action> {
    if let [word] = words
        && matches(word, RULES)
    {
        return Some(Action::List);
    }
    let (league, setting, value) = match words {
        [league @ .., setting, verb, value] if VERBS.contains(verb) => (league, setting, value),
        [league @ .., setting, value] => (league, setting, value),
        _ => return None,
    };
    Some(Action::Set {
        league: WrittenLeague::try_new(league.join(" ")).ok()?,
        rule: rule(setting, value)?,
    })
}

fn rule(setting: &str, value: &str) -> Option<Rule> {
    if ACCOUNTS.iter().any(|accounts| matches(setting, accounts)) {
        return sharing(value).map(Rule::Accounts);
    }
    if matches(setting, UNLINKING) {
        return unlinking(value).map(Rule::Unlinking);
    }
    None
}

fn sharing(value: &str) -> Option<Sharing> {
    if matches(value, "shared") {
        Some(Sharing::Shared)
    } else if matches(value, "separate") {
        Some(Sharing::Separate)
    } else {
        None
    }
}

fn unlinking(value: &str) -> Option<Unlinking> {
    if matches(value, "allowed") {
        Some(Unlinking::Allowed)
    } else if matches(value, "forbidden") {
        Some(Unlinking::Forbidden)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
