use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};
use url::Url;

use crate::chat::{ChannelId, ChannelName, ChannelTopic, MessageId, TopicName};

use super::model::{Place, Source};

// https://zulip.com/api/construct-narrow
const CHANNEL_OPERATOR: &str = "channel";
const LEGACY_CHANNEL_OPERATOR: &str = "stream";
const TOPIC_OPERATOR: &str = "topic";
const MESSAGE_OPERATOR: &str = "near";
const MESSAGE_FILTER: &str = "id";

// https://zulip.com/api/zulip-urls
const NARROW: &str = "narrow/";
const UNENCODED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'!')
    .remove(b'~')
    .remove(b'*')
    .remove(b'\'');

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkMistake {
    NotALink,
    NotAPlace,
    OtherSite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Message(MessageId),
    Topic {
        channel: LinkedChannel,
        topic: TopicName,
    },
    Channel(LinkedChannel),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkedChannel {
    Id(ChannelId),
    Named(ChannelName),
}

pub fn linked(text: &str, site: &Url) -> Result<Link, LinkMistake> {
    let text = text.trim();
    if let Some(reference) = text
        .strip_prefix("#**")
        .and_then(|rest| rest.strip_suffix("**"))
    {
        return linked_reference(reference);
    }
    let link =
        Url::parse(markdown_target(text).unwrap_or(text)).map_err(|_| LinkMistake::NotALink)?;
    if link.origin() != site.origin() {
        return Err(LinkMistake::OtherSite);
    }
    let terms = link
        .fragment()
        .and_then(|fragment| fragment.strip_prefix(NARROW))
        .ok_or(LinkMistake::NotALink)?;
    linked_narrow(terms)
}

pub fn link_to(source: &Source, site: &Url) -> Url {
    match source {
        Source::Message(id) => narrow_link(&format!("{MESSAGE_FILTER}/{}", id.0), site),
        Source::Topic(topic) => topic_link(topic, site),
    }
}

pub fn place_link(place: &Place, site: &Url) -> Url {
    match place {
        Place::Channel(channel) => narrow_link(&format!("{CHANNEL_OPERATOR}/{}", channel.0), site),
        Place::Topic(topic) => topic_link(topic, site),
    }
}

pub fn topic_link(topic: &ChannelTopic, site: &Url) -> Url {
    narrow_link(
        &format!(
            "{CHANNEL_OPERATOR}/{}/{TOPIC_OPERATOR}/{}",
            topic.channel.0,
            encoded(&topic.name)
        ),
        site,
    )
}

fn narrow_link(terms: &str, site: &Url) -> Url {
    let mut link = site.clone();
    link.set_fragment(Some(&format!("{NARROW}{terms}")));
    link
}

fn markdown_target(text: &str) -> Option<&str> {
    let (_, target) = text.strip_prefix('[')?.split_once("](")?;
    target.strip_suffix(')')
}

fn linked_reference(reference: &str) -> Result<Link, LinkMistake> {
    if let Some(id) = reference
        .rsplit_once('@')
        .and_then(|(_, id)| id.parse().ok())
    {
        return Ok(Link::Message(MessageId(id)));
    }
    let named = |channel| {
        ChannelName::try_new(channel)
            .map(LinkedChannel::Named)
            .map_err(|_| LinkMistake::NotALink)
    };
    match reference.split_once('>') {
        Some((channel, topic)) => Ok(Link::Topic {
            channel: named(channel)?,
            topic: TopicName::try_new(topic).map_err(|_| LinkMistake::NotALink)?,
        }),
        None => Ok(Link::Channel(named(reference)?)),
    }
}

fn linked_narrow(terms: &str) -> Result<Link, LinkMistake> {
    let terms: Vec<&str> = terms.split('/').collect();
    let operand = |wanted: &[&str]| {
        terms.chunks(2).find_map(|term| match term {
            [operator, operand] if wanted.contains(operator) => Some(*operand),
            _ => None,
        })
    };
    if let Some(id) = operand(&[MESSAGE_OPERATOR]) {
        return id
            .parse()
            .map(|id| Link::Message(MessageId(id)))
            .map_err(|_| LinkMistake::NotALink);
    }
    match (
        operand(&[CHANNEL_OPERATOR, LEGACY_CHANNEL_OPERATOR]),
        operand(&[TOPIC_OPERATOR]),
    ) {
        (Some(channel), Some(topic)) => Ok(Link::Topic {
            channel: linked_channel(channel)?,
            topic: TopicName::try_new(decoded(topic)?).map_err(|_| LinkMistake::NotALink)?,
        }),
        (Some(channel), None) => Ok(Link::Channel(linked_channel(channel)?)),
        _ => Err(LinkMistake::NotALink),
    }
}

fn linked_channel(operand: &str) -> Result<LinkedChannel, LinkMistake> {
    if let Some(id) = operand.split('-').next().and_then(|id| id.parse().ok()) {
        return Ok(LinkedChannel::Id(ChannelId(id)));
    }
    ChannelName::try_new(decoded(operand)?)
        .map(LinkedChannel::Named)
        .map_err(|_| LinkMistake::NotALink)
}

fn decoded(operand: &str) -> Result<String, LinkMistake> {
    percent_decode_str(&operand.replace('.', "%"))
        .decode_utf8()
        .map(String::from)
        .map_err(|_| LinkMistake::NotALink)
}

fn encoded(operand: &str) -> String {
    utf8_percent_encode(operand, UNENCODED)
        .to_string()
        .replace('%', ".")
}

#[cfg(test)]
mod tests;
