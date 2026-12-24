mod parsing;

use std::collections::HashMap;
use std::convert::Infallible;
use std::time::Duration;

use kameo::Actor;
use kameo::actor::{ActorRef, Spawn};
use kameo::message::{Context, Message};
use url::Url;

use crate::chat::{
    ChannelId, ChannelTopic, ChatUserId, FullName, IncomingMessage, MessageId, MessageText,
    TopicName,
};
use crate::commands::{Entry, Handling, Help, Listener, Section};
use crate::telemetry::{actor_name, cause_of};

use super::Config;
use super::link::{Link, LinkMistake, LinkedChannel, link_to, place_link};
use super::model::{BotName, NewResponse, Place, Response, ResponseId, Source};
use super::phrase::{Matching, Phrase};
use super::shown::{code, phrase_shown, response_shown};
use super::{Chat, ReadError, ResponseBots, Responses, ResponsesError, Tagged};
use parsing::{Mistake, parse};

const PREVIEW_LENGTH: usize = 60;
const SIGNING_IN: &str = "My response bots are still signing in to Zulip. Try again shortly.";
const UNKNOWN_PLACE: &str = "I can't use one of the places after `in`. Its channel may not exist, or it may be a private channel that I can't join.";
const REFUSAL: &str = "Only moderators can manage saved responses.";
const FAILURE: &str = "Something went wrong on my side. Please try again later.";
const CONTENTS: [Entry; 1] = [Entry {
    section: Section::Moderators,
    command: "response",
    summary: "save responses to phrases",
}];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Help(Help<()>),
    ResponseHelp,
    Add(Draft),
    List(Option<Phrase>),
    Remove(ResponseId),
    Mistake(Mistake),
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draft {
    pub phrase: Phrase,
    pub matching: Matching,
    pub bot: Option<BotTag>,
    pub link: Link,
    pub places: Vec<Link>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotTag {
    User(ChatUserId),
    Named(FullName),
}

#[derive(Debug)]
pub struct ResponseCommand {
    sender: ChatUserId,
    message: MessageId,
    action: Action,
}

impl ResponseCommand {
    fn new(message: &IncomingMessage, action: Option<Action>) -> Option<Self> {
        let action = match action? {
            Action::Help(_) if !message.role.moderates() => return None,
            _ if !message.role.moderates() => Action::Refused,
            action => action,
        };
        Some(Self {
            sender: message.sender,
            message: message.id,
            action,
        })
    }
}

#[derive(Debug)]
pub struct ResponseCommands<R, L, B> {
    responses: R,
    chat: L,
    bots: B,
    site: Url,
    cooldown: Duration,
    log_topic: TopicName,
    added_by: HashMap<MessageId, ResponseId>,
}

impl<R: Responses, L: Chat, B: ResponseBots> ResponseCommands<R, L, B> {
    #[must_use]
    pub fn new(responses: R, chat: L, bots: B, site: Url, config: &Config) -> Self {
        Self {
            responses,
            chat,
            bots,
            site,
            cooldown: config.cooldown,
            log_topic: config.log_topic.clone(),
            added_by: HashMap::new(),
        }
    }

    async fn answer(&mut self, command: ResponseCommand) -> Handling {
        let outcome = match command.action {
            Action::Help(Help::Contents) => return Handling::Contents(&CONTENTS),
            Action::Help(Help::Page(())) | Action::ResponseHelp => Ok(self.help()),
            Action::Add(draft) => self.add(draft, command.sender, command.message).await,
            Action::List(phrase) => self.list(phrase.as_ref()).await,
            Action::Remove(id) => self.remove(id).await,
            Action::Mistake(mistake) => Ok(self.explain(mistake)),
            Action::Refused => Ok(REFUSAL.to_owned()),
        };
        Handling::answered(outcome.unwrap_or_else(|error| {
            tracing::error!(error = %error, error.cause = cause_of(&error), "response command failed");
            FAILURE.to_owned()
        }))
    }

    async fn add(
        &mut self,
        draft: Draft,
        sender: ChatUserId,
        message: MessageId,
    ) -> Result<String, ResponsesError> {
        let bot = match draft.bot.map(|tag| self.bot_tagged(&tag)).transpose() {
            Ok(bot) => bot,
            Err(refusal) => return Ok(refusal),
        };
        let (source, messages) = match self.read_source(&draft.link).await {
            Ok(read) => read,
            Err(error) => return Ok(refusal(error, unreadable(&draft.link))),
        };
        let places = match self.join_places(&draft.places).await {
            Ok(places) => places,
            Err(error) => return Ok(refusal(error, UNKNOWN_PLACE)),
        };
        let response = NewResponse {
            phrase: draft.phrase,
            matching: draft.matching,
            source,
            bot,
            places,
            added_by: sender,
        };
        let confirmation = self.confirmation(&response, &messages);
        let id = self.responses.add(response).await?;
        let replacement = self
            .replace_earlier(message, id)
            .await?
            .map(|earlier| format!(" It replaces response `{earlier}`."))
            .unwrap_or_default();
        Ok(format!(
            "Response `{id}` answers {confirmation}.{replacement}"
        ))
    }

    fn confirmation(&self, response: &NewResponse, messages: &[MessageText]) -> String {
        let answer = match &response.source {
            Source::Message(_) => messages
                .first()
                .map(|markdown| preview(markdown))
                .unwrap_or_default(),
            Source::Topic(_) => format!("any message in {}", link_to(&response.source, &self.site)),
        };
        format!(
            "{} with {answer}{}{}",
            phrase_shown(&response.phrase, response.matching),
            as_bot(response.bot.as_ref()),
            self.places_shown(&response.places)
        )
    }

    fn bot_tagged(&self, tag: &BotTag) -> Result<BotName, String> {
        let tagged = match tag {
            BotTag::User(user) => self.bots.tagged(*user),
            BotTag::Named(name) => self.bots.named(name),
        };
        match tagged {
            Tagged::Bot(bot) => Ok(bot),
            Tagged::SigningIn => Err(SIGNING_IN.to_owned()),
            Tagged::NotABot => Err(format!(
                "{} is not one of my response bots. Tag one of them, or leave the tag out and I answer myself.",
                tag_shown(tag)
            )),
        }
    }

    async fn read_source(&self, link: &Link) -> Result<(Source, Vec<MessageText>), ReadError> {
        let source = match link {
            Link::Message(id) => Source::Message(*id),
            Link::Topic { channel, topic } => {
                Source::Topic(self.joined_topic(channel, topic).await?)
            }
            Link::Channel(_) => return Err(ReadError::Unreadable),
        };
        let messages = source.messages(&self.chat).await?;
        Ok((source, messages))
    }

    async fn join_places(&self, places: &[Link]) -> Result<Vec<Place>, ReadError> {
        let mut joined = Vec::new();
        for place in places {
            joined.push(match place {
                Link::Channel(channel) => Place::Channel(self.joined(channel).await?),
                Link::Topic { channel, topic } => {
                    Place::Topic(self.joined_topic(channel, topic).await?)
                }
                Link::Message(_) => return Err(ReadError::Unreadable),
            });
        }
        Ok(joined)
    }

    async fn joined_topic(
        &self,
        channel: &LinkedChannel,
        topic: &TopicName,
    ) -> Result<ChannelTopic, ReadError> {
        Ok(ChannelTopic {
            channel: self.joined(channel).await?,
            name: topic.clone(),
        })
    }

    async fn joined(&self, channel: &LinkedChannel) -> Result<ChannelId, ReadError> {
        match channel {
            LinkedChannel::Id(id) => {
                self.chat.join(*id).await?;
                Ok(*id)
            }
            LinkedChannel::Named(name) => self.chat.join_named(name).await,
        }
    }

    fn places_shown(&self, places: &[Place]) -> String {
        if places.is_empty() {
            return String::new();
        }
        let links: Vec<String> = places
            .iter()
            .map(|place| place_link(place, &self.site).to_string())
            .collect();
        format!(", only in {}", links.join(", "))
    }

    async fn replace_earlier(
        &mut self,
        message: MessageId,
        id: ResponseId,
    ) -> Result<Option<ResponseId>, ResponsesError> {
        Ok(match self.added_by.insert(message, id) {
            Some(earlier) if earlier != id => {
                self.responses.remove(earlier).await?.then_some(earlier)
            }
            _ => None,
        })
    }

    async fn list(&self, phrase: Option<&Phrase>) -> Result<String, ResponsesError> {
        let responses = self.responses.list(phrase).await?;
        if responses.is_empty() {
            return Ok(phrase.map_or_else(
                || "There are no saved responses.".to_owned(),
                |phrase| format!("There are no saved responses to {}.", code(phrase)),
            ));
        }
        let lines: Vec<String> = responses
            .iter()
            .map(|response| self.line(response))
            .collect();
        Ok(format!("Saved responses:\n{}", lines.join("\n")))
    }

    async fn remove(&self, id: ResponseId) -> Result<String, ResponsesError> {
        Ok(if self.responses.remove(id).await? {
            format!("Removed response `{id}`.")
        } else {
            format!("There is no response `{id}`. Use `response list` to see the ids.")
        })
    }

    fn help(&self) -> String {
        format!(
            "**Responses**\n\
             Save responses to phrases: when a saved phrase appears in a channel message, I answer in the same topic with one of its responses, chosen at random.\n\
             - `response add \"<phrase>\" <message link>` answers the phrase with the linked message, like `response add \"gg\" <message link>`.\n\
             - `response add \"<phrase>\" <topic link>` answers the phrase with any one of the messages in the linked topic, like `response add \"rules\" <topic link>`.\n\
             - `response add exact \"<phrase>\" <link>` does the same, but the phrase matches only in exactly the case you type, like `response add exact \"GG\" <message link>`.\n\
             - `response add @**<bot>** \"<phrase>\" <link>` answers as one of my response bots instead of me. With `exact`, the tag goes after it.\n\
             - `response add \"<phrase>\" <link> in <channel or topic> ...` answers only in those channels and topics, like `response add \"gg\" <message link> in #**chess** #**chess>openings**`.\n\
             - `response list` lists the saved responses, their ids, and links to their messages and topics. Add a phrase to list only its responses, like `response list \"gg\"`.\n\
             - `response remove <id>` removes a response, like `response remove 3`.\n\
             \n\
             A phrase matches whole words, in any case unless it was added with `exact`. I read the linked messages and topics each time I answer, so edits and new or deleted messages count right away; from a topic I read its newest 1000 messages. When a phrase has several responses, every message they link to is equally likely. To follow a topic, I subscribe to its channel: when the whole topic is renamed, resolved or moved to a channel I am in, its responses follow it, and I say so in the topic `{}` of its new channel. A topic moved to a channel I am not in is lost, so add it again with its new link. Messages from me and from Zulip's notification bot are never answers. After I answer a phrase in a topic, I wait {} before I answer it there again.",
            self.log_topic.as_str(),
            humantime::format_duration(self.cooldown)
        )
    }

    fn explain(&self, mistake: Mistake) -> String {
        match mistake {
            Mistake::Unknown => self.help(),
            Mistake::Add => "Use `response add \"<phrase>\" <message or topic link>`, with the phrase in double quotes, or `response add exact \"<phrase>\" <message or topic link>` to match only that case. To answer as a response bot, tag it just before the phrase.".to_owned(),
            Mistake::List => "Use `response list`, or `response list \"<phrase>\"` for the responses to one phrase.".to_owned(),
            Mistake::Remove => "Use `response remove <id>`. `response list` shows the ids.".to_owned(),
            Mistake::EmptyPhrase => "The phrase between the quotes is empty.".to_owned(),
            Mistake::Bot => "I can't tell which user that tag names. Tag the bot by choosing it from the list Zulip shows as you type its name.".to_owned(),
            Mistake::Link(LinkMistake::NotALink) => "That is not a link to a message or a topic. To copy one, open the message's menu and choose **Copy link to message**, or the topic's menu and choose **Copy link to topic**.".to_owned(),
            Mistake::Link(LinkMistake::NotAPlace) => "The places after `in` are channels or topics, like `#**chess**` or `#**chess>openings**`, not messages.".to_owned(),
            Mistake::Link(LinkMistake::OtherSite) => format!("That link is to another site. Link to a message or a topic on {}.", self.site),
        }
    }

    fn line(&self, response: &Response) -> String {
        format!(
            "- {}{}: {}{}",
            response_shown(response),
            as_bot(response.bot.as_ref()),
            link_to(&response.source, &self.site),
            self.places_shown(&response.places)
        )
    }
}

const fn unreadable(link: &Link) -> &'static str {
    match link {
        Link::Message(_) => {
            "I can't read that message. It may have been deleted, or it may be in a private channel that I am not subscribed to."
        }
        Link::Topic { .. } | Link::Channel(_) => {
            "I can't read any messages in that topic. It may be empty or renamed, or it may be in a private channel that I can't join."
        }
    }
}

fn tag_shown(tag: &BotTag) -> String {
    match tag {
        BotTag::User(user) => format!("@_**|{}**", user.0),
        BotTag::Named(name) => format!("@_**{name}**"),
    }
}

fn as_bot(bot: Option<&BotName>) -> String {
    bot.map(|bot| format!(" as response bot `{bot}`"))
        .unwrap_or_default()
}

fn refusal(error: ReadError, unreadable: &str) -> String {
    match error {
        ReadError::Unreadable => unreadable.to_owned(),
        ReadError::Failed(cause) => {
            tracing::warn!(error = %cause, error.cause = cause_of(&*cause), "could not read a linked message, topic or channel");
            FAILURE.to_owned()
        }
    }
}

fn preview(markdown: &str) -> String {
    let first_line = markdown
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default();
    let mut shown: String = first_line.chars().take(PREVIEW_LENGTH).collect();
    if shown.len() < first_line.len() || markdown.trim() != first_line {
        shown.push('\u{2026}');
    }
    code(&shown)
}

impl<R: Responses, L: Chat, B: ResponseBots> ResponseCommands<R, L, B> {
    pub fn listen(self) -> (ActorRef<Self>, Listener) {
        let site = self.site.clone();
        let response_commands = Self::spawn(self);
        let listener = Listener::new(
            move |message: &IncomingMessage| {
                ResponseCommand::new(message, parse(&message.text, &site))
            },
            response_commands
                .clone()
                .reply_recipient::<ResponseCommand>(),
        );
        (response_commands, listener)
    }
}

impl<R: Responses, L: Chat, B: ResponseBots> Actor for ResponseCommands<R, L, B> {
    type Args = Self;
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        response_commands: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(response_commands))
    }
}

impl<R: Responses, L: Chat, B: ResponseBots> Message<ResponseCommand>
    for ResponseCommands<R, L, B>
{
    type Reply = Handling;

    async fn handle(
        &mut self,
        command: ResponseCommand,
        _: &mut Context<Self, Self::Reply>,
    ) -> Handling {
        self.answer(command).await
    }
}

#[cfg(test)]
mod tests;
