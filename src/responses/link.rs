use url::Url;

use crate::chat::MessageId;

use super::model::Source;

// https://zulip.com/api/construct-narrow
const MESSAGE_OPERATOR: &str = "near";
const MESSAGE_FILTER: &str = "id";

// https://zulip.com/api/zulip-urls
const NARROW: &str = "narrow/";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkMistake {
    NotALink,
    OtherSite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Linked {
    Message(MessageId),
}

pub fn linked(text: &str, site: &Url) -> Result<Linked, LinkMistake> {
    let text = text.trim();
    if let Some(reference) = text
        .strip_prefix("#**")
        .and_then(|rest| rest.strip_suffix("**"))
    {
        return linked_reference(reference);
    }
    let link = Url::parse(text).map_err(|_| LinkMistake::NotALink)?;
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
    }
}

fn narrow_link(terms: &str, site: &Url) -> Url {
    let mut link = site.clone();
    link.set_fragment(Some(&format!("{NARROW}{terms}")));
    link
}

fn linked_reference(reference: &str) -> Result<Linked, LinkMistake> {
    if let Some(id) = reference
        .rsplit_once('@')
        .and_then(|(_, id)| id.parse().ok())
    {
        return Ok(Linked::Message(MessageId(id)));
    }
    Err(LinkMistake::NotALink)
}

fn linked_narrow(terms: &str) -> Result<Linked, LinkMistake> {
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
            .map(|id| Linked::Message(MessageId(id)))
            .map_err(|_| LinkMistake::NotALink);
    }
    Err(LinkMistake::NotALink)
}

#[cfg(test)]
mod tests;
