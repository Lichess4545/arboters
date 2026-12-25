use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::error::SendError;
use kameo::message::{Context, Message};
use url::Url;

use crate::chat::{
    ChannelId, ChannelTopic, Conversation, Messenger, OutgoingMessage, TopicMoved, TopicName,
    WatchTopicMoves,
};
use crate::telemetry::{actor_name, cause_of};

use super::Config;
use super::link::topic_link;
use super::model::Followed;
use super::shown::response_shown;
use super::{Chat, Responses};

#[derive(Debug, thiserror::Error)]
#[error("the topic follower could not watch the inbox for moved topics")]
pub struct MovesUnavailable(#[from] SendError<WatchTopicMoves>);

#[derive(Debug)]
pub struct TopicFollower<R, M, L> {
    responses: R,
    messenger: M,
    chat: L,
    site: Url,
    log_topic: TopicName,
}

impl<R: Responses, M: Messenger, L: Chat> TopicFollower<R, M, L> {
    #[must_use]
    pub fn new(responses: R, messenger: M, chat: L, site: Url, config: &Config) -> Self {
        Self {
            responses,
            messenger,
            chat,
            site,
            log_topic: config.log_topic.clone(),
        }
    }

    async fn follow(&self, TopicMoved { from, to }: TopicMoved) {
        let followed = match self.responses.follow(&from, &to).await {
            Ok(followed) => followed,
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), "could not move responses to their topic's new place");
                return;
            }
        };
        if followed.moved.is_empty() && followed.dropped.is_empty() {
            return;
        }
        tracing::info!(
            responses = followed.moved.len(),
            dropped_responses = followed.dropped.len(),
            "responses followed their topic"
        );
        let text = self.moved(&from, &to, &followed);
        self.log(to.channel, text).await;
    }

    fn moved(&self, from: &ChannelTopic, to: &ChannelTopic, followed: &Followed) -> String {
        let moved = followed
            .moved
            .iter()
            .map(|response| format!("\n- {} moved with it.", response_shown(response)));
        let dropped = followed.dropped.iter().map(|dropped| {
            format!(
                "\n- `{}` was dropped, because response `{}` already answers its phrase there.",
                dropped.id, dropped.kept
            )
        });
        let lines: Vec<String> = moved.chain(dropped).collect();
        format!(
            "The topic {} moved to {}:{}",
            topic_link(from, &self.site),
            topic_link(to, &self.site),
            lines.concat()
        )
    }

    async fn log(&self, channel: ChannelId, text: String) {
        let channel = match self.chat.channel_name(channel).await {
            Ok(channel) => channel,
            Err(error) => {
                tracing::warn!(error = %error, error.cause = cause_of(&error), "could not find the channel to log a followed topic in");
                return;
            }
        };
        let log = Conversation::Topic {
            channel,
            topic: self.log_topic.clone(),
        };
        if let Err(error) = self.messenger.send(&log, &OutgoingMessage::new(text)).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), "could not log a followed topic");
        }
    }
}

impl<R: Responses, M: Messenger, L: Chat> Actor for TopicFollower<R, M, L> {
    type Args = (Self, Recipient<WatchTopicMoves>);
    type Error = MovesUnavailable;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    async fn on_start(
        (follower, inbox): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        inbox
            .tell(WatchTopicMoves(actor_ref.recipient::<TopicMoved>()))
            .await?;
        Ok(follower)
    }
}

impl<R: Responses, M: Messenger, L: Chat> Message<TopicMoved> for TopicFollower<R, M, L> {
    type Reply = ();

    async fn handle(&mut self, moved: TopicMoved, _: &mut Context<Self, Self::Reply>) {
        self.follow(moved).await;
    }
}

#[cfg(test)]
mod tests;
