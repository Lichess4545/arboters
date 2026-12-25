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
use super::model::{Response, ResponseId};
use super::shown::response_shown;
use super::{Chat, InboxUnavailable, ReadError, Responses, metrics};

#[derive(Debug)]
pub struct Responder<R, M, L> {
    responses: R,
    messenger: M,
    chat: L,
    site: Url,
    cooldown: Cooldown,
    log_topic: TopicName,
    reported: HashSet<ResponseId>,
    choices: StdRng,
}

impl<R: Responses, M: Messenger, L: Chat> Responder<R, M, L> {
    #[must_use]
    pub fn new(
        responses: R,
        messenger: M,
        chat: L,
        site: Url,
        config: &Config,
        choices: StdRng,
    ) -> Self {
        Self {
            responses,
            messenger,
            chat,
            site,
            cooldown: Cooldown::new(config.cooldown),
            log_topic: config.log_topic.clone(),
            reported: HashSet::new(),
            choices,
        }
    }

    async fn answer(&mut self, message: OverheardMessage) {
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
        for responses in by_phrase(responses, &message.text).values() {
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
        let (options, left_out) = self.options(responses).await;
        for (response, why) in left_out {
            self.report_once(response, &why, &message.channel).await;
        }
        let Some((chosen, markdown)) = options.choose(&mut self.choices) else {
            metrics::unreadable();
            return;
        };
        let reply = OutgoingMessage::new(markdown.as_str().to_owned());
        if let Err(error) = self.messenger.send(topic, &reply).await {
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

    async fn options<'a>(
        &self,
        responses: &'a [Response],
    ) -> (
        Vec<(&'a Response, MessageText)>,
        Vec<(&'a Response, LeftOut)>,
    ) {
        let mut options = Vec::new();
        let mut left_out = Vec::new();
        for response in responses {
            match response.source.messages(&self.chat).await {
                Ok(messages) => {
                    options.extend(messages.into_iter().map(|markdown| (response, markdown)));
                }
                Err(error) => {
                    tracing::warn!(
                        error = %error,
                        error.cause = cause_of(&error),
                        response_id = response.id.0,
                        "a response's message or topic could not be read, so it is left out"
                    );
                    if matches!(error, ReadError::Unreadable) {
                        left_out.push((response, LeftOut::Unreadable));
                    }
                }
            }
        }
        (options, left_out)
    }

    async fn report_once(&mut self, response: &Response, why: &LeftOut, channel: &ChannelName) {
        if !self.reported.insert(response.id) {
            return;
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
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum LeftOut {
    Unreadable,
}

fn by_phrase(responses: Vec<Response>, text: &MessageText) -> BTreeMap<String, Vec<Response>> {
    let mut by_phrase: BTreeMap<String, Vec<Response>> = BTreeMap::new();
    for response in responses {
        if response.phrase.appears_in(text, response.matching) {
            by_phrase
                .entry(response.phrase.ignoring_case())
                .or_default()
                .push(response);
        }
    }
    by_phrase
}

impl<R: Responses, M: Messenger, L: Chat> Actor for Responder<R, M, L> {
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

impl<R: Responses, M: Messenger, L: Chat> Message<OverheardMessage> for Responder<R, M, L> {
    type Reply = ();

    async fn handle(&mut self, message: OverheardMessage, _: &mut Context<Self, Self::Reply>) {
        self.answer(message).await;
    }
}

#[cfg(test)]
mod tests;
