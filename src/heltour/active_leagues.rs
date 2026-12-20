use std::fmt;

use crate::chat::spelling::{Found, closest};
use crate::lichess::Clock;

use super::league::{League, WrittenLeague};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActiveLeagues {
    pub leagues: Vec<League>,
}

impl ActiveLeagues {
    pub(crate) fn find(&self, written: &WrittenLeague) -> Found<&League> {
        let leagues = &self.leagues;
        let written = written.as_str();
        let named = leagues
            .iter()
            .find(|league| league.tag.as_str() == written)
            .or_else(|| {
                leagues
                    .iter()
                    .find(|league| same_words(league.name.as_str(), written))
            });
        if let Some(league) = named {
            return Found::One(league);
        }
        if let Some(clock) = time_control(written) {
            return leagues
                .iter()
                .filter(|league| league.time_control == Some(clock))
                .collect::<Vec<_>>()
                .into();
        }
        closest(
            written,
            leagues.iter().map(|league| (league.tag.as_str(), league)),
        )
    }

    pub(crate) fn listed(&self) -> String {
        if self.leagues.is_empty() {
            "No league is active right now.".to_owned()
        } else {
            format!(
                "The active leagues are {}.",
                quoted_tags(&self.leagues).join(", ")
            )
        }
    }

    pub(crate) fn example(&self) -> String {
        self.leagues
            .first()
            .map_or_else(|| "<league>".to_owned(), |league| league.tag.to_string())
    }

    pub(crate) fn not_active(&self, written: &impl fmt::Display) -> String {
        format!("`{written}` is not an active league. {}", self.listed())
    }

    pub(crate) fn not_found(&self, written: &WrittenLeague, found: &Found<&League>) -> String {
        match found {
            Found::Several(leagues) => format!(
                "`{written}` could be {}. Write its tag.",
                quoted_tags(leagues.iter().copied()).join(" or ")
            ),
            Found::One(_) | Found::Nothing => self.not_active(written),
        }
    }
}

pub fn quoted_tags<'a>(leagues: impl IntoIterator<Item = &'a League>) -> Vec<String> {
    leagues
        .into_iter()
        .map(|league| format!("`{}`", league.tag))
        .collect()
}

fn same_words(name: &str, written: &str) -> bool {
    name.split_whitespace()
        .map(str::to_lowercase)
        .eq(written.split_whitespace().map(str::to_lowercase))
}

fn time_control(written: &str) -> Option<Clock> {
    let (minutes, increment) = written.split_once('+')?;
    Some(Clock {
        initial_seconds: minutes.trim().parse::<u32>().ok()?.checked_mul(60)?,
        increment_seconds: increment.trim().parse().ok()?,
    })
}

#[cfg(test)]
mod tests;
