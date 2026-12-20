use crate::chat::spelling::Found;
use crate::chat::{ChannelName, TopicName};
use crate::heltour::league::WrittenLeague;
use crate::heltour::{ActiveLeagues, League};

#[derive(Debug, PartialEq, Eq)]
pub struct Named<'a> {
    pub leagues: Vec<&'a League>,
    pub rest: Vec<String>,
}

pub fn named_in<'a>(words: &[String], active: &'a ActiveLeagues) -> Option<Named<'a>> {
    let ins = words
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, word)| word.eq_ignore_ascii_case("in"))
        .map(|(at, _)| at);
    for at in ins {
        for end in (at + 2..=words.len()).rev() {
            let Some(leagues) = words
                .get(at + 1..end)
                .and_then(|written| found(active, written))
            else {
                continue;
            };
            let rest = words
                .iter()
                .enumerate()
                .filter(|(index, _)| !(at..end).contains(index))
                .map(|(_, word)| word.clone())
                .collect();
            return Some(Named { leagues, rest });
        }
    }
    None
}

fn found<'a>(active: &'a ActiveLeagues, written: &[String]) -> Option<Vec<&'a League>> {
    match active.find(&WrittenLeague::try_new(written.join(" ")).ok()?) {
        Found::One(league) => Some(vec![league]),
        Found::Several(leagues) => Some(leagues),
        Found::Nothing => None,
    }
}

pub fn named_by<'a>(
    channel: &ChannelName,
    topic: &TopicName,
    active: &'a ActiveLeagues,
) -> Vec<&'a League> {
    let named = |place: &str| -> Vec<&'a League> {
        active
            .leagues
            .iter()
            .filter(|league| names(place, league))
            .collect()
    };
    let by_topic = named(topic.as_str());
    if by_topic.is_empty() {
        named(channel.as_str())
    } else {
        by_topic
    }
}

fn names(place: &str, league: &League) -> bool {
    let place = place.to_lowercase();
    let time_control = league
        .time_control
        .map(|clock| format!("{}+{}", clock.initial_seconds / 60, clock.increment_seconds));
    contains_word(&place, league.tag.as_str())
        || contains_word(&place, &league.name.to_lowercase())
        || time_control.is_some_and(|time_control| contains_word(&place, &time_control))
}

fn contains_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(at, _)| {
        let before = text.get(..at).and_then(|before| before.chars().next_back());
        let after = text
            .get(at + word.len()..)
            .and_then(|after| after.chars().next());
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

#[cfg(test)]
mod tests;
