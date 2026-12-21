use std::collections::BTreeMap;

use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::error::SendError;
use kameo::message::{Context, Message};
use rand::rngs::StdRng;
use rand::seq::IndexedRandom;
use tokio::time::Instant;

use crate::chat::{Conversation, Messenger, OutgoingMessage, Overhear, OverheardMessage};
use crate::telemetry::{actor_name, cause_of};

use super::Config;
use super::cooldown::Cooldown;
use super::model::{Response, Responses};

#[derive(Debug, thiserror::Error)]
#[error("the responder could not overhear the inbox")]
pub struct InboxUnavailable(#[from] SendError<Overhear>);

#[derive(Debug)]
pub struct Responder<R, M> {
    responses: R,
    messenger: M,
    cooldown: Cooldown,
    choices: StdRng,
}

impl<R: Responses, M: Messenger> Responder<R, M> {
    #[must_use]
    pub fn new(responses: R, messenger: M, config: &Config, choices: StdRng) -> Self {
        Self {
            responses,
            messenger,
            cooldown: Cooldown::new(config.cooldown),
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
        let now = Instant::now();
        for choices in by_phrase(responses, &message.text).values() {
            let Some(chosen) = choices.choose(&mut self.choices) else {
                continue;
            };
            if self
                .cooldown
                .fires(&message.channel, &message.topic, &chosen.phrase, now)
            {
                self.post(&message, chosen).await;
            }
        }
    }

    async fn post(&self, message: &OverheardMessage, response: &Response) {
        let topic = Conversation::Topic {
            channel: message.channel.clone(),
            topic: message.topic.clone(),
        };
        let reply = OutgoingMessage::new(response.markdown.as_str().to_owned());
        if let Err(error) = self.messenger.send(&topic, &reply).await {
            tracing::warn!(
                error = %error,
                error.cause = cause_of(&error),
                response_id = response.id.0,
                "could not post a response"
            );
        }
    }
}

fn by_phrase(responses: Vec<Response>, text: &str) -> BTreeMap<String, Vec<Response>> {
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

impl<R: Responses, M: Messenger> Actor for Responder<R, M> {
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

impl<R: Responses, M: Messenger> Message<OverheardMessage> for Responder<R, M> {
    type Reply = ();

    async fn handle(&mut self, message: OverheardMessage, _: &mut Context<Self, Self::Reply>) {
        self.answer(message).await;
    }
}

#[cfg(test)]
mod tests;
