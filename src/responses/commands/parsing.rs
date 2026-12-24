use url::Url;

use super::{Action, BotTag, Draft};
use crate::chat::{ChatUserId, FullName};
use crate::commands::asked_for_help;
use crate::responses::ResponseId;
use crate::responses::link::{LinkMistake, linked};
use crate::responses::phrase::{Matching, Phrase};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mistake {
    Unknown,
    Add,
    List,
    Remove,
    EmptyPhrase,
    Bot,
    Link(LinkMistake),
}

const OPENING_QUOTES: [char; 2] = ['"', '\u{201c}'];
const CLOSING_QUOTES: [char; 2] = ['"', '\u{201d}'];

pub fn parse(text: &str, site: &Url) -> Option<Action> {
    if let Some(help) = asked_for_help(text, [("response", ())]) {
        return Some(Action::Help(help));
    }
    let (first, rest) = first_word(text);
    match first.to_lowercase().as_str() {
        "response" | "responses" => Some(response(rest, site)),
        _ => None,
    }
}

fn first_word(text: &str) -> (&str, &str) {
    let text = text.trim();
    text.split_once(char::is_whitespace)
        .map_or((text, ""), |(word, rest)| (word, rest.trim()))
}

fn response(text: &str, site: &Url) -> Action {
    let (verb, rest) = first_word(text);
    match verb.to_lowercase().as_str() {
        "" | "help" if rest.is_empty() => Action::ResponseHelp,
        "add" => add(rest, site).unwrap_or_else(Action::Mistake),
        "list" if rest.is_empty() => Action::List(None),
        "list" => match quoted(rest) {
            Some((inside, "")) => {
                phrase(inside).map_or_else(Action::Mistake, |phrase| Action::List(Some(phrase)))
            }
            _ => Action::Mistake(Mistake::List),
        },
        "remove" => rest
            .trim_start_matches('#')
            .parse()
            .map_or(Action::Mistake(Mistake::Remove), |id| {
                Action::Remove(ResponseId(id))
            }),
        _ => Action::Mistake(Mistake::Unknown),
    }
}

fn add(text: &str, site: &Url) -> Result<Action, Mistake> {
    let (matching, text) = match first_word(text) {
        (word, rest) if word.eq_ignore_ascii_case("exact") => (Matching::ExactCase, rest),
        _ => (Matching::AnyCase, text),
    };
    let (bot, text) = tagged_bot(text)?;
    let (inside, link) = quoted(text).ok_or(Mistake::Add)?;
    let phrase = phrase(inside)?;
    if link.is_empty() {
        return Err(Mistake::Add);
    }
    Ok(Action::Add(Draft {
        phrase,
        matching,
        bot,
        link: linked(link, site).map_err(Mistake::Link)?,
    }))
}

fn tagged_bot(text: &str) -> Result<(Option<BotTag>, &str), Mistake> {
    let Some(mention) = text
        .strip_prefix("@_**")
        .or_else(|| text.strip_prefix("@**"))
    else {
        return Ok((None, text));
    };
    let (inside, rest) = mention.split_once("**").ok_or(Mistake::Bot)?;
    Ok((Some(bot_tag(inside)?), rest.trim_start()))
}

fn bot_tag(inside: &str) -> Result<BotTag, Mistake> {
    match inside.rsplit_once('|') {
        Some((_, id)) => id
            .parse()
            .map(|id| BotTag::User(ChatUserId(id)))
            .map_err(|_| Mistake::Bot),
        None => FullName::try_new(inside)
            .map(BotTag::Named)
            .map_err(|_| Mistake::Bot),
    }
}

fn quoted(text: &str) -> Option<(&str, &str)> {
    let (inside, after) = text
        .strip_prefix(OPENING_QUOTES)?
        .split_once(CLOSING_QUOTES)?;
    Some((inside, after.trim()))
}

fn phrase(text: &str) -> Result<Phrase, Mistake> {
    Phrase::try_new(text).map_err(|_| Mistake::EmptyPhrase)
}

#[cfg(test)]
mod tests;
