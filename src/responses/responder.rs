use std::collections::{BTreeMap, HashSet};

use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::message::{Context, Message};
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use tokio::time::Instant;
use url::Url;

use crate::chat::{
    ChannelName, Conversation, MessageText, Messenger, OutgoingMessage, Overhear, OverheardMessage,
    TopicName,
};
use crate::telemetry::{actor_name, cause_of};

use super::Config;
use super::cooldown::Cooldown;
use super::link::link_to;
use super::model::{BotName, Response, ResponseId};
use super::shown::response_shown;
use super::tag::Heard;
use super::{
    BotStanding, Chat, InboxUnavailable, ReadError, ResponseBots, Responses, Tagged, metrics,
};

#[derive(Debug)]
pub struct Responder<R, M, B, L> {
    responses: R,
    messenger: M,
    bots: B,
    chat: L,
    site: Url,
    cooldown: Cooldown,
    log_topic: TopicName,
    reported: HashSet<ResponseId>,
    choices: StdRng,
}

impl<R: Responses, M: Messenger, B: ResponseBots, L: Chat> Responder<R, M, B, L> {
    #[must_use]
    pub fn new(
        responses: R,
        messenger: M,
        bots: B,
        chat: L,
        site: Url,
        config: &Config,
        choices: StdRng,
    ) -> Self {
        Self {
            responses,
            messenger,
            bots,
            chat,
            site,
            cooldown: Cooldown::new(config.cooldown),
            log_topic: config.log_topic.clone(),
            reported: HashSet::new(),
            choices,
        }
    }

    async fn answer(&mut self, message: OverheardMessage) {
        if matches!(self.bots.tagged(message.sender), Tagged::Bot(_)) {
            return;
        }
        let responses = match self.responses.list(None).await {
            Ok(responses) => responses,
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), "could not look up responses");
                return;
            }
        };
        let topic = Conversation::Topic {
            channel: message.channel.clone(),
            topic: message.topic.clone(),
        };
        let allowed = responses
            .into_iter()
            .filter(|response| response.answers_in(message.channel_id, &message.topic));
        let heard = Heard::new(&message.text, &self.bots);
        for responses in by_phrase(allowed, &heard).values() {
            self.answer_phrase(responses, &message, &topic).await;
        }
    }

    async fn answer_phrase(
        &mut self,
        responses: &[Response],
        message: &OverheardMessage,
        topic: &Conversation,
    ) {
        let Some(phrase) = responses.first().map(|response| &response.phrase) else {
            return;
        };
        if !self
            .cooldown
            .fires(&message.channel, &message.topic, phrase, Instant::now())
        {
            metrics::cooling_down();
            return;
        }
        let read = self.options(responses).await;
        for (response, why) in read.left_out {
            self.report_once(response, &why, &message.channel).await;
        }
        let Some((chosen, markdown)) = read.options.choose(&mut self.choices) else {
            if read.without_bot == responses.len() {
                metrics::without_bot();
            } else {
                metrics::unreadable();
            }
            return;
        };
        let reply = OutgoingMessage::new(markdown.as_str().to_owned());
        let posted = match &chosen.bot {
            None => self.messenger.send(topic, &reply).await,
            Some(bot) => self.bots.send_as(bot, topic, &reply).await,
        };
        if let Err(error) = posted {
            metrics::failed();
            tracing::warn!(
                error = %error,
                error.cause = cause_of(&error),
                response_id = chosen.id.0,
                "could not post a response"
            );
        } else {
            metrics::posted();
        }
    }

    async fn options<'a>(&self, responses: &'a [Response]) -> Read<'a> {
        let mut read = Read::default();
        for response in responses {
            match self.bot_standing(response) {
                BotStanding::SignedIn => {}
                BotStanding::SigningIn => {
                    read.without_bot += 1;
                    continue;
                }
                BotStanding::NotConfigured => {
                    read.without_bot += 1;
                    if let Some(bot) = &response.bot {
                        read.left_out
                            .push((response, LeftOut::BotNotConfigured(bot.clone())));
                    }
                    continue;
                }
            }
            match response.source.messages(&self.chat).await {
                Ok(messages) => read
                    .options
                    .extend(messages.into_iter().map(|markdown| (response, markdown))),
                Err(error) => {
                    tracing::warn!(
                        error = %error,
                        error.cause = cause_of(&error),
                        response_id = response.id.0,
                        "a response's message or topic could not be read, so it is left out"
                    );
                    if matches!(error, ReadError::Unreadable) {
                        read.left_out.push((response, LeftOut::Unreadable));
                    }
                }
            }
        }
        read
    }

    fn bot_standing(&self, response: &Response) -> BotStanding {
        let Some(bot) = &response.bot else {
            return BotStanding::SignedIn;
        };
        let standing = self.bots.standing(bot);
        if standing == BotStanding::SigningIn {
            tracing::debug!(response_id = response.id.0, response_bot = %bot, "a response's bot has not signed in yet, so it is left out");
        }
        standing
    }

    async fn report_once(&mut self, response: &Response, why: &LeftOut, channel: &ChannelName) {
        if !self.reported.insert(response.id) {
            return;
        }
        if let LeftOut::BotNotConfigured(bot) = why {
            tracing::error!(response_id = response.id.0, response_bot = %bot, "a response's bot is not configured, so it is left out");
        }
        let log = Conversation::Topic {
            channel: channel.clone(),
            topic: self.log_topic.clone(),
        };
        let text = self.report(response, why);
        if let Err(error) = self.messenger.send(&log, &OutgoingMessage::new(text)).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), response_id = response.id.0, "could not log a response that was left out");
        }
    }

    fn report(&self, response: &Response, why: &LeftOut) -> String {
        let shown = response_shown(response);
        match why {
            LeftOut::Unreadable => format!(
                "Response {shown} has nothing I can read at {}, so it is left out. Its message may have been deleted, or its topic emptied or moved to a channel I am not in. Add it again with a new link.",
                link_to(&response.source, &self.site)
            ),
            LeftOut::BotNotConfigured(bot) => format!(
                "Response {shown} is left out: its puppet bot `{bot}` is not configured, or could not sign in. Add it again with a configured puppet bot, or without one."
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LeftOut {
    Unreadable,
    BotNotConfigured(BotName),
}

#[derive(Debug, Default)]
struct Read<'a> {
    options: Vec<(&'a Response, MessageText)>,
    left_out: Vec<(&'a Response, LeftOut)>,
    without_bot: usize,
}

fn by_phrase(
    responses: impl Iterator<Item = Response>,
    heard: &Heard<'_>,
) -> BTreeMap<String, Vec<Response>> {
    let mut by_phrase: BTreeMap<String, Vec<Response>> = BTreeMap::new();
    for response in responses {
        if response.heard_in(heard) {
            by_phrase
                .entry(response.phrase.ignoring_case())
                .or_default()
                .push(response);
        }
    }
    by_phrase
}

impl<R: Responses, M: Messenger, B: ResponseBots, L: Chat> Actor for Responder<R, M, B, L> {
    type Args = (Self, Recipient<Overhear>);
    type Error = InboxUnavailable;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    async fn on_start(
        (responder, inbox): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        inbox
            .tell(Overhear(actor_ref.recipient::<OverheardMessage>()))
            .await?;
        Ok(responder)
    }
}

impl<R: Responses, M: Messenger, B: ResponseBots, L: Chat> Message<OverheardMessage>
    for Responder<R, M, B, L>
{
    type Reply = ();

    async fn handle(&mut self, message: OverheardMessage, _: &mut Context<Self, Self::Reply>) {
        self.answer(message).await;
    }
}

#[cfg(test)]
mod tests;
