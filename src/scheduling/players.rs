use std::collections::BTreeSet;

use crate::heltour::League;
use crate::lichess::UserId;

use super::{Pairing, Round};

#[derive(Debug)]
pub struct LeagueRounds<'a> {
    pub league: &'a League,
    pub rounds: Vec<Round>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match<'a> {
    pub league: &'a League,
    pub round: &'a Round,
    pub pairing: &'a Pairing,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Search<'a> {
    One(Match<'a>),
    Several(Vec<Match<'a>>),
    Unpaired,
    OnePlayer,
    NoPlayer,
}

pub fn search<'a>(words: &[String], leagues: &'a [LeagueRounds<'a>]) -> Search<'a> {
    let named = named_players(words);
    let mut matches = Vec::new();
    let mut players = BTreeSet::new();
    for match_ in every_pairing(leagues) {
        let [white, black] = [&match_.pairing.white, &match_.pairing.black];
        players.extend(
            [white, black]
                .into_iter()
                .filter(|player| named.contains(*player)),
        );
        if named.contains(white) && named.contains(black) {
            matches.push(match_);
        }
    }
    match (matches.len(), players.len()) {
        (0, 0) => Search::NoPlayer,
        (0, 1) => Search::OnePlayer,
        (0, _) => Search::Unpaired,
        (1, _) => matches.pop().map_or(Search::NoPlayer, Search::One),
        _ => Search::Several(matches),
    }
}

pub fn pairings_of<'a>(player: &UserId, leagues: &'a [LeagueRounds<'a>]) -> Vec<Match<'a>> {
    every_pairing(leagues)
        .filter(|match_| plays_in(match_.pairing)(player))
        .collect()
}

fn every_pairing<'a>(leagues: &'a [LeagueRounds<'a>]) -> impl Iterator<Item = Match<'a>> {
    leagues.iter().flat_map(|rounds| {
        rounds.rounds.iter().flat_map(move |round| {
            round.pairings.iter().map(move |pairing| Match {
                league: rounds.league,
                round,
                pairing,
            })
        })
    })
}

fn named_players(words: &[String]) -> BTreeSet<UserId> {
    words.iter().filter_map(|word| player_named(word)).collect()
}

fn player_named(word: &str) -> Option<UserId> {
    UserId::try_new(
        word.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-')),
    )
    .ok()
}

pub fn without_players(words: &[String], is_player: impl Fn(&UserId) -> bool) -> Vec<&str> {
    words
        .iter()
        .filter(|word| !player_named(word).is_some_and(|player| is_player(&player)))
        .map(String::as_str)
        .collect()
}

pub fn plays_in(pairing: &Pairing) -> impl Fn(&UserId) -> bool + '_ {
    move |player| *player == pairing.white || *player == pairing.black
}

pub fn plays_in_any<'a>(leagues: &'a [LeagueRounds<'a>]) -> impl Fn(&UserId) -> bool + 'a {
    move |player| every_pairing(leagues).any(|match_| plays_in(match_.pairing)(player))
}

#[cfg(test)]
mod tests;
