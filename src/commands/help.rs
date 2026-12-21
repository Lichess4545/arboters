use std::fmt;

use crate::chat::Role;
use crate::chat::spelling::{Found, closest};

const HELP: &str = "help";
const DETAILS: &str = "Send `help <command>` for details.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Everyone,
    Moderators,
}

impl Section {
    pub(super) const fn shown_to(self, role: Role) -> bool {
        match self {
            Self::Everyone => true,
            Self::Moderators => role.moderates(),
        }
    }

    const fn title(self) -> &'static str {
        match self {
            Self::Everyone => "**Commands**",
            Self::Moderators => "**Moderator commands**",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub section: Section,
    pub command: &'static str,
    pub summary: &'static str,
}

impl fmt::Display for Entry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "- `{}`: {}", self.command, self.summary)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Help<T> {
    Contents,
    Page(T),
}

pub fn asked_for_help<'a, T>(
    text: &str,
    pages: impl IntoIterator<Item = (&'a str, T)>,
) -> Option<Help<T>> {
    let mut words = text.split_whitespace().map(str::to_lowercase);
    if words.next()? != HELP {
        return None;
    }
    let Some(command) = words.next() else {
        return Some(Help::Contents);
    };
    Some(match closest(&command, pages) {
        Found::One(page) => Help::Page(page),
        Found::Several(_) | Found::Nothing => Help::Contents,
    })
}

pub(super) fn contents(entries: &[Entry]) -> String {
    let sections: Vec<String> = [Section::Everyone, Section::Moderators]
        .into_iter()
        .filter_map(|section| listed(section, entries))
        .collect();
    format!("{}\n\n{DETAILS}", sections.join("\n\n"))
}

fn listed(section: Section, entries: &[Entry]) -> Option<String> {
    let lines: Vec<String> = entries
        .iter()
        .filter(|entry| entry.section == section)
        .map(ToString::to_string)
        .collect();
    (!lines.is_empty()).then(|| format!("{}\n{}", section.title(), lines.join("\n")))
}

#[cfg(test)]
mod tests;
