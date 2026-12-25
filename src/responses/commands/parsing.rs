use url::Url;

use super::{Action, BotTag, Draft};
use crate::chat::{ChatUserId, FullName};
use crate::commands::asked_for_help;
use crate::responses::ResponseId;
use crate::responses::link::{Link, LinkMistake, linked};
use crate::responses::phrase::{Extent, Matching, Phrase};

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
    let (Options { matching, extent }, text) = options(text)?;
    let (bot, text) = tagged_bot(text)?;
    let (inside, rest) = quoted(text).ok_or(Mistake::Add)?;
    let phrase = phrase(inside)?;
    let (link, rest) = next_link(rest).ok_or(Mistake::Add)?;
    Ok(Action::Add(Draft {
        phrase,
        matching,
        extent,
        bot,
        link: source(link, site)?,
        places: places(rest, site)?,
    }))
}

struct Options {
    matching: Matching,
    extent: Extent,
}

fn options(mut text: &str) -> Result<(Options, &str), Mistake> {
    let (mut matching, mut extent) = (None, None);
    loop {
        let (word, rest) = first_word(text);
        match word.to_lowercase().as_str() {
            "exact-case" | "exact" => chosen_once(&mut matching, Matching::ExactCase)?,
            "whole-message" => chosen_once(&mut extent, Extent::WholeMessage)?,
            _ => {
                let options = Options {
                    matching: matching.unwrap_or(Matching::AnyCase),
                    extent: extent.unwrap_or(Extent::Anywhere),
                };
                return Ok((options, text));
            }
        }
        text = rest;
    }
}

fn chosen_once<T>(option: &mut Option<T>, value: T) -> Result<(), Mistake> {
    option.replace(value).map_or(Ok(()), |_| Err(Mistake::Add))
}

fn source(text: &str, site: &Url) -> Result<Link, Mistake> {
    match linked(text, site).map_err(Mistake::Link)? {
        Link::Channel(_) => Err(Mistake::Link(LinkMistake::NotALink)),
        link => Ok(link),
    }
}

fn place(text: &str, site: &Url) -> Result<Link, Mistake> {
    match linked(text, site).map_err(Mistake::Link)? {
        Link::Message(_) => Err(Mistake::Link(LinkMistake::NotAPlace)),
        link => Ok(link),
    }
}

fn places(text: &str, site: &Url) -> Result<Vec<Link>, Mistake> {
    let mut places = Vec::new();
    let mut rest = match first_word(text) {
        ("", _) => return Ok(places),
        (word, rest) if word.eq_ignore_ascii_case("in") && !rest.is_empty() => rest,
        _ => return Err(Mistake::Add),
    };
    while let Some((link, after)) = next_link(rest) {
        places.push(place(link, site)?);
        rest = after;
    }
    Ok(places)
}

fn next_link(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let (link, rest) = text.split_at_checked(link_end(text)?)?;
    (!link.is_empty()).then(|| (link, rest.trim_start()))
}

fn link_end(text: &str) -> Option<usize> {
    if let Some(reference) = text.strip_prefix("#**") {
        return Some(reference.find("**")? + "#****".len());
    }
    let (label, target) = text.split_at_checked(label_end(text)?)?;
    Some(label.len() + target.find(char::is_whitespace).unwrap_or(target.len()))
}

fn label_end(text: &str) -> Option<usize> {
    if text.starts_with('[') {
        text.find("](")
    } else {
        Some(0)
    }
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
