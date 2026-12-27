mod parsing;

use std::collections::HashMap;
use std::convert::Infallible;
use std::time::Duration;

use kameo::Actor;
use kameo::actor::{ActorRef, Spawn};
use kameo::message::{Context, Message};
use url::Url;

use crate::chat::{
    ChannelId, ChannelTopic, ChatUserId, IncomingMessage, MessageId, MessageText, TopicName,
    silent_mention,
};
use crate::commands::{Entry, Handling, Help, Listener, Section};
use crate::telemetry::{actor_name, cause_of};

use super::Config;
use super::link::{Link, LinkMistake, LinkedChannel, link_to, place_link};
use super::model::{BotName, NewResponse, Place, Response, ResponseId, Source};
use super::phrase::{Extent, Matching, Phrase};
use super::shown::{code, phrase_shown, response_shown};
use super::tag::{BotTag, Tagging};
use super::{Chat, ReadError, ResponseBots, Responses, ResponsesError, Tagged};
use parsing::{Mistake, parse};

const PREVIEW_LENGTH: usize = 60;
const SIGNING_IN: &str = "My puppet bots are still signing in to Zulip. Try again shortly.";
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
    pub extent: Extent,
    pub tagging: Tagging,
    pub bot: Option<BotTag>,
    pub link: Link,
    pub places: Vec<Link>,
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
            extent: draft.extent,
            tagging: draft.tagging,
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
            phrase_shown(
                &response.phrase,
                response.matching,
                response.extent,
                response.tagging
            ),
            as_bot(response.bot.as_ref()),
            self.places_shown(&response.places)
        )
    }

    fn bot_tagged(&self, tag: &BotTag) -> Result<BotName, String> {
        match tag.resolved_by(&self.bots) {
            Tagged::Bot(bot) => Ok(bot),
            Tagged::SigningIn => Err(SIGNING_IN.to_owned()),
            Tagged::NotABot | Tagged::MainBot => Err(format!(
                "{} is not one of my puppet bots. Tag one of them, or leave the tag out and I respond myself.",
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
        let commands: Vec<String> = self
            .help_commands()
            .iter()
            .map(|(title, command, explanation)| {
                format!("```spoiler {title}\n{command}\n{explanation}\n```")
            })
            .collect();
        format!(
            "**Responses**\n\
             The `response` commands allow you to configure this bot and its puppet bots to respond to certain trigger phrases with saved responses. When one of the configured trigger phrases appears in a message in a channel, I, or one of my puppet bots, will respond in the same topic with one of the preconfigured responses. If multiple responses are configured for the same trigger phrase, then the response given is chosen at random.\n\
             \n\
             {commands}\n\
             \n\
             I read the linked message or topic every time I respond, so edits, new messages, and deleted messages take effect right away. From a topic, I only use its newest 1000 messages. If a trigger phrase has more than one response, I pick from all of their messages together, so each message has the same chance of being chosen.\n\
             \n\
             When you add a topic, I join its channel so I can keep track of it. If the topic is renamed, resolved, or moved to another channel I'm in, its responses move with it, and I post a note in `{log_topic}` in its new channel. If it's moved to a channel I'm not in, I lose track of it, and you'll need to add it again with its new link.\n\
             \n\
             I skip messages from me, my puppet bots, and Zulip's notification bot when picking a response. After I respond to a trigger phrase in a topic, I wait {cooldown} before responding to it in that topic again. This setting can be changed by my maintainers.",
            commands = commands.join("\n\n"),
            log_topic = self.log_topic.as_str(),
            cooldown = humantime::format_duration(self.cooldown)
        )
    }

    fn help_commands(&self) -> [(&'static str, &'static str, String); 7] {
        [
            (
                "Respond with a message",
                "`response add \"<trigger-phrase>\" <message link>`",
                "Configures me (and not one of my puppet bots) to respond to the trigger phrase with the contents of the linked message. For example, if you configure me with `response add \"gg\" <message link>`, I will respond to \"gg\". Note that I will respond to it when it shows up anywhere in the message, except if it's part of a word, like \"suggested\".".to_owned(),
            ),
            (
                "Respond from a topic",
                "`response add \"<trigger-phrase>\" <topic link>`",
                "Configures me to respond to the trigger phrase with one of the messages in the linked topic, picked at random. For example, `response add \"magic 8 ball\" <topic link>`.".to_owned(),
            ),
            (
                "Options",
                "`response add <options> \"<trigger-phrase>\" <link>`",
                "Changes when I respond. `exact-case` responds only when the trigger phrase appears in exactly the case you typed. `whole-message` responds only when the trigger phrase is the entire message. `when-tagged` responds only when the message tags whoever responds: me, or the puppet bot that responds instead of me. Tagging another bot doesn't count, and the tag itself isn't part of the message, so with `response add when-tagged whole-message @**Tips Bot** \"gg\" <message link>`, my puppet bot responds to `@**Tips Bot** gg`. Use any of them together, like `response add whole-message exact-case \"ELO\" <message link>`.".to_owned(),
            ),
            (
                "Respond as a puppet bot",
                "`response add @**<puppet bot>** \"<trigger-phrase>\" <link>`",
                format!(
                    "Configures one of my puppet bots to respond instead of me. Tag it by picking it from the list Zulip shows when you type `@`. Options go before the tag, like `response add exact-case @**Tips Bot** \"GG\" <message link>`.{}",
                    self.puppets_shown()
                ),
            ),
            (
                "Limit where",
                "`response add \"<trigger-phrase>\" <link> in <channels or topics>`",
                "Limits where I, or my puppet bots, will respond to the trigger phrase. For example, with `response add \"gg\" <message link> in #**chess** #**off-topic>memes**`, I only respond to \"gg\" in the #**chess** channel and in the #**off-topic>memes** topic.".to_owned(),
            ),
            (
                "List",
                "`response list`",
                "Shows every saved response, with its id, its options, and a link to the message or topic it responds with. For example, `response list \"gg\"` shows only the responses to \"gg\".".to_owned(),
            ),
            (
                "Remove",
                "`response remove <id>`",
                "Deletes a saved response. You can find its id with `response list`. For example, `response remove 3`.".to_owned(),
            ),
        ]
    }

    fn puppets_shown(&self) -> String {
        let puppets = self.bots.signed_in();
        if puppets.is_empty() {
            return String::new();
        }
        let mentions: Vec<String> = puppets.iter().map(silent_mention).collect();
        format!(" My puppet bots: {}.", mentions.join(", "))
    }

    fn explain(&self, mistake: Mistake) -> String {
        match mistake {
            Mistake::Unknown => self.help(),
            Mistake::Add => "Use `response add \"<trigger-phrase>\" <message or topic link>`, with the trigger phrase in double quotes. Options such as `exact-case`, `whole-message` and `when-tagged` go first, each at most once, then the tag of a puppet bot if you want one to respond instead of me.".to_owned(),
            Mistake::List => "Use `response list`, or `response list \"<trigger-phrase>\"` for the responses to one trigger phrase.".to_owned(),
            Mistake::Remove => "Use `response remove <id>`. `response list` shows the ids.".to_owned(),
            Mistake::EmptyPhrase => "The trigger phrase between the quotes is empty.".to_owned(),
            Mistake::Bot => "I can't tell which user that tag names. Tag the puppet bot by choosing it from the list Zulip shows as you type its name.".to_owned(),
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
        BotTag::Named(name) => silent_mention(name),
    }
}

fn as_bot(bot: Option<&BotName>) -> String {
    bot.map(|bot| format!(" as puppet bot `{bot}`"))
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
