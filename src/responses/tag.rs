use std::ops::Range;

use crate::chat::{ChatUserId, FullName};

use super::model::BotName;
use super::{ResponseBots, Tagged};

// https://zulip.com/help/mention-a-user-or-group
const MENTION_OPENINGS: [&str; 2] = ["@_**", "@**"];
// https://github.com/zulip/zulip/blob/main/zerver/lib/mention.py
const BEFORE_MENTION_ALLOWED: [char; 7] = ['\'', '"', '(', '{', '[', '/', '<'];
// https://github.com/zulip/zulip/blob/main/zerver/lib/mention.py
const WILDCARDS: [&str; 5] = ["all", "everyone", "channel", "stream", "topic"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotTag {
    User(ChatUserId),
    Named(FullName),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tagging {
    Optional,
    Required,
}

#[derive(Debug)]
pub struct NotAUserTag;

impl BotTag {
    pub fn resolved_by(&self, bots: &impl ResponseBots) -> Tagged {
        match self {
            Self::User(user) => bots.tagged(*user),
            Self::Named(name) => bots.named(name),
        }
    }
}

pub fn leading_tag(text: &str) -> Result<Option<(BotTag, &str)>, NotAUserTag> {
    let Some(mention) = MENTION_OPENINGS
        .iter()
        .find_map(|opening| text.strip_prefix(opening))
    else {
        return Ok(None);
    };
    let (inside, rest) = mention.split_once('*').ok_or(NotAUserTag)?;
    let rest = rest.strip_prefix('*').ok_or(NotAUserTag)?;
    Ok(Some((bot_tag(inside)?, rest)))
}

fn bot_tag(inside: &str) -> Result<BotTag, NotAUserTag> {
    if WILDCARDS.contains(&inside) {
        return Err(NotAUserTag);
    }
    match inside.rsplit_once('|') {
        Some((_, id)) => id
            .parse()
            .map(|id| BotTag::User(ChatUserId(id)))
            .map_err(|_| NotAUserTag),
        None => FullName::try_new(inside)
            .map(BotTag::Named)
            .map_err(|_| NotAUserTag),
    }
}

fn tags_in(text: &str) -> impl Iterator<Item = (Range<usize>, BotTag)> {
    text.char_indices().filter_map(|(at, _)| {
        let (before, from) = text.split_at_checked(at)?;
        if !may_start_tag(before.chars().next_back()) {
            return None;
        }
        let (tag, rest) = leading_tag(from).ok()??;
        Some((at..text.len() - rest.len(), tag))
    })
}

fn may_start_tag(before: Option<char>) -> bool {
    before.is_none_or(|before| before.is_whitespace() || BEFORE_MENTION_ALLOWED.contains(&before))
}

#[derive(Debug)]
pub struct Heard<'a> {
    text: &'a str,
    tags: Vec<(Range<usize>, Tagged)>,
}

impl<'a> Heard<'a> {
    pub fn new(text: &'a str, bots: &impl ResponseBots) -> Self {
        let tags = tags_in(text)
            .map(|(span, tag)| (span, tag.resolved_by(bots)))
            .collect();
        Self { text, tags }
    }

    pub const fn text(&self) -> &str {
        self.text
    }

    pub fn without_tags_of(&self, responder: Option<&BotName>) -> Option<String> {
        let spans: Vec<&Range<usize>> = self
            .tags
            .iter()
            .filter(|(_, tagged)| names(tagged, responder))
            .map(|(span, _)| span)
            .collect();
        (!spans.is_empty()).then(|| self.without(&spans))
    }

    fn without(&self, spans: &[&Range<usize>]) -> String {
        let mut kept = String::with_capacity(self.text.len());
        let mut from = 0;
        for span in spans {
            kept.extend(self.text.get(from..span.start));
            from = span.end;
        }
        kept.extend(self.text.get(from..));
        kept
    }
}

fn names(tagged: &Tagged, responder: Option<&BotName>) -> bool {
    match (tagged, responder) {
        (Tagged::MainBot, None) => true,
        (Tagged::Bot(bot), Some(responder)) => bot == responder,
        _ => false,
    }
}

#[cfg(test)]
mod tests;
