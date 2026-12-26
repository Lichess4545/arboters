use std::collections::BTreeSet;

use reqwest::StatusCode;

use crate::chat::{ChannelId, ChannelName, ChannelTopic, MessageId, MessageText};
use crate::responses::{Chat, ReadError};

use super::api::{Api, ApiError};
use super::inbox::NOTIFICATION_BOT;
use super::{Config, ResponseBotsConfig};

#[derive(Clone, Debug)]
pub struct ZulipMessageReader {
    api: Api,
    not_answers: BTreeSet<String>,
}

impl ZulipMessageReader {
    #[must_use]
    pub fn new(http: reqwest::Client, config: &Config) -> Self {
        Self {
            api: Api::new(http, config),
            not_answers: BTreeSet::from([
                NOTIFICATION_BOT.to_owned(),
                config.email.as_str().to_owned(),
            ]),
        }
    }

    #[must_use]
    pub fn ignoring(mut self, bots: &ResponseBotsConfig) -> Self {
        self.not_answers.extend(
            bots.accounts
                .values()
                .map(|account| account.email.as_str().to_owned()),
        );
        self
    }
}

impl Chat for ZulipMessageReader {
    async fn read(&self, id: MessageId) -> Result<MessageText, ReadError> {
        self.api
            .markdown_of(id)
            .await
            .map_err(read_error("markdown_of"))
    }

    async fn read_topic(&self, topic: &ChannelTopic) -> Result<Vec<MessageText>, ReadError> {
        let messages = self
            .api
            .messages_in(topic.channel, &topic.name)
            .await
            .map_err(read_error("messages_in"))?;
        let read = messages.len();
        let answers: Vec<MessageText> = messages
            .into_iter()
            .filter(|message| !self.not_answers.contains(&message.sender_email))
            .map(|message| message.content)
            .collect();
        tracing::debug!(
            zulip_channel_id = topic.channel.0,
            zulip_messages = read,
            skipped_messages = read - answers.len(),
            "read the messages of a saved response's topic"
        );
        Ok(answers)
    }

    async fn join_named(&self, name: &ChannelName) -> Result<ChannelId, ReadError> {
        let channel = self
            .api
            .channel_named(name)
            .await
            .map_err(read_error("channel_named"))?;
        self.api
            .subscribe(name)
            .await
            .map_err(read_error("subscribe"))?;
        Ok(channel)
    }

    async fn join(&self, channel: ChannelId) -> Result<(), ReadError> {
        let name = self.channel_name(channel).await?;
        self.api
            .subscribe(&name)
            .await
            .map_err(read_error("subscribe"))
    }

    async fn channel_name(&self, channel: ChannelId) -> Result<ChannelName, ReadError> {
        self.api
            .channel_name(channel)
            .await
            .map_err(read_error("channel_name"))
    }
}

fn read_error(zulip_request: &'static str) -> impl FnOnce(ApiError) -> ReadError {
    move |error| {
        if !matches!(
            error,
            ApiError::Rejected {
                status: StatusCode::BAD_REQUEST,
                ..
            }
        ) {
            return ReadError::Failed(Box::new(error));
        }
        tracing::warn!(error = %error, zulip_request, "zulip refused a read for a saved response");
        ReadError::Unreadable
    }
}

#[cfg(test)]
mod tests;
