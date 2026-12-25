use std::time::Duration;

use nutype::nutype;
use reqwest::{Method, RequestBuilder, StatusCode};
use secrecy::{ExposeSecret, SecretString};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Deserializer};
use url::Url;

use crate::chat::{
    ChannelId, ChannelName, ChannelTopic, ChatUserId, Conversation, Email, Emoji, FullName,
    MessageId, MessageText, OutgoingMessage, Role, TopicMoved, TopicName,
};
use crate::telemetry::cause_of;
use crate::telemetry::metrics::measured;

use super::{BotEmail, Config};

const ZULIP: &str = "Zulip";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const LONG_POLL_TIMEOUT: Duration = Duration::from_secs(90);
const EVENT_TYPES: &str = r#"["message","update_message","realm_user","reaction"]"#;
const FETCHED_EVENT_TYPES: &str = r#"["message","update_message","realm"]"#;

struct UnicodeEmoji {
    name: &'static str,
    code: &'static str,
}

// https://github.com/zulip/zulip/blob/main/tools/setup/emoji/emoji_names.py
const CHECK: UnicodeEmoji = UnicodeEmoji {
    name: "check",
    code: "2705",
};
const ROBOT: UnicodeEmoji = UnicodeEmoji {
    name: "robot",
    code: "1f916",
};
const TIME_TICKING: UnicodeEmoji = UnicodeEmoji {
    name: "time_ticking",
    code: "23f3",
};
const RAISING_HAND: UnicodeEmoji = UnicodeEmoji {
    name: "raising_hand",
    code: "1f64b",
};

// https://zulip.com/api/add-reaction
const UNICODE_EMOJI: &str = "unicode_emoji";

// https://zulip.com/api/get-messages
const NEWEST: &str = "newest";
const RECOMMENDED_BATCH_SIZE: &str = "1000";

// https://zulip.com/api/construct-narrow
const CHANNEL_OPERATOR: &str = "channel";
const TOPIC_OPERATOR: &str = "topic";

#[derive(Clone, Debug)]
pub struct Api {
    http: reqwest::Client,
    site: Url,
    email: BotEmail,
    key: SecretString,
}

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("zulip request failed")]
    Request(#[from] reqwest::Error),
    #[error("zulip answered {status} with a body that is not a zulip response")]
    Unreadable {
        status: StatusCode,
        #[source]
        cause: serde_json::Error,
    },
    #[error("zulip no longer has the event queue")]
    BadEventQueue,
    #[error("zulip rejected the request ({status}): {reason}")]
    Rejected { status: StatusCode, reason: String },
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Bot {
    #[serde(rename = "user_id")]
    pub id: ChatUserId,
    pub full_name: FullName,
}

#[nutype(
    validate(not_empty),
    derive(Debug, Clone, PartialEq, Eq, Deref, Deserialize, Display)
)]
pub struct QueueId(String);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub struct EventId(i64);

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Queue {
    #[serde(rename = "queue_id")]
    pub id: QueueId,
    pub last_event_id: EventId,
    #[serde(
        rename = "realm_signup_announcements_stream_id",
        alias = "realm_signup_notifications_stream_id",
        deserialize_with = "channel_unless_disabled"
    )]
    pub signup_announcements: Option<ChannelId>,
}

#[derive(Debug)]
pub struct Batch {
    pub last_event_id: Option<EventId>,
    pub events: Vec<Event>,
}

#[derive(Debug)]
pub enum Event {
    Message(Delivery),
    Edit(Edit),
    Joined(Person),
    Reaction(Reaction),
}

#[derive(Debug, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum UserChange {
    Add {
        person: Person,
    },
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Person {
    pub user_id: ChatUserId,
    pub full_name: FullName,
    pub delivery_email: Option<Email>,
}

#[derive(Debug, Deserialize)]
pub struct Reaction {
    pub message_id: MessageId,
    pub user_id: ChatUserId,
    op: ReactionOp,
    #[serde(rename = "reaction_type")]
    kind: ReactionType,
    emoji_code: EmojiCode,
}

impl Reaction {
    pub const fn confirms(&self) -> bool {
        matches!(
            (&self.op, &self.kind, &self.emoji_code),
            (ReactionOp::Add, ReactionType::Unicode, EmojiCode::ThumbsUp)
        )
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum ReactionOp {
    Add,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
enum ReactionType {
    #[serde(rename = "unicode_emoji")]
    Unicode,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
enum EmojiCode {
    #[serde(rename = "1f44d")]
    ThumbsUp,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Edit {
    pub message_id: MessageId,
    pub user_id: Option<ChatUserId>,
    #[serde(default)]
    pub rendering_only: bool,
    pub content: Option<String>,
    pub flags: Vec<Flag>,
    pub stream_id: Option<ChannelId>,
    new_stream_id: Option<ChannelId>,
    orig_subject: Option<TopicName>,
    subject: Option<TopicName>,
    propagate_mode: Option<PropagateMode>,
}

impl Edit {
    pub fn topic_moved(&self) -> Option<TopicMoved> {
        if self.propagate_mode != Some(PropagateMode::ChangeAll) {
            return None;
        }
        let from = ChannelTopic {
            channel: self.stream_id?,
            name: self.orig_subject.clone()?,
        };
        let to = ChannelTopic {
            channel: self.new_stream_id.unwrap_or(from.channel),
            name: self.subject.clone().unwrap_or_else(|| from.name.clone()),
        };
        Some(TopicMoved { from, to })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PropagateMode {
    ChangeAll,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Delivery {
    pub message: Message,
    pub flags: Vec<Flag>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    Mentioned,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub sender_id: ChatUserId,
    pub sender_email: String,
    pub sender_full_name: FullName,
    pub content: String,
    #[serde(flatten)]
    pub place: Place,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Place {
    Stream {
        display_recipient: ChannelName,
        stream_id: ChannelId,
        subject: TopicName,
    },
    Private {
        display_recipient: Vec<Recipient>,
    },
}

#[derive(Debug, Deserialize)]
pub struct Recipient {
    pub id: ChatUserId,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Outcome {
    Success,
    Error,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum ErrorCode {
    BadEventQueueId,
    ReactionAlreadyExists,
    ReactionDoesNotExist,
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Envelope {
    result: Outcome,
    code: Option<ErrorCode>,
    #[serde(default)]
    msg: String,
}

#[derive(Deserialize)]
struct Events {
    events: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct Numbered {
    id: EventId,
    #[serde(rename = "type")]
    kind: EventKind,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum EventKind {
    Message,
    UpdateMessage,
    RealmUser,
    Reaction,
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
pub struct Member {
    pub user_id: ChatUserId,
    pub full_name: FullName,
    pub is_active: bool,
}

#[derive(Deserialize)]
struct Members {
    members: Vec<Member>,
}

#[derive(Deserialize)]
struct UserEnvelope {
    user: UserRole,
}

#[derive(Deserialize)]
struct UserRole {
    role: u16,
}

#[derive(Deserialize)]
struct LinkedMessageEnvelope {
    message: LinkedMessage,
}

#[derive(Deserialize)]
struct LinkedMessage {
    content: MessageText,
}

#[derive(Deserialize)]
struct TopicMessages {
    messages: Vec<TopicMessage>,
}

#[derive(Debug, Deserialize)]
pub struct TopicMessage {
    pub sender_email: String,
    pub content: MessageText,
}

#[derive(Deserialize)]
struct FoundChannel {
    stream_id: ChannelId,
}

#[derive(Deserialize)]
struct ChannelEnvelope {
    stream: NamedChannel,
}

#[derive(Deserialize)]
struct NamedChannel {
    name: ChannelName,
}

#[derive(Deserialize)]
struct SentMessage {
    id: MessageId,
}

const fn unicode_emoji(emoji: Emoji) -> UnicodeEmoji {
    match emoji {
        Emoji::Check => CHECK,
        Emoji::Robot => ROBOT,
        Emoji::Hourglass => TIME_TICKING,
        Emoji::RaisingHand => RAISING_HAND,
    }
}

const fn role_from(value: u16) -> Role {
    match value {
        100 => Role::Owner,
        200 => Role::Administrator,
        300 => Role::Moderator,
        400 => Role::Member,
        _ => Role::Guest,
    }
}

impl Api {
    #[must_use]
    pub fn new(http: reqwest::Client, config: &Config) -> Self {
        Self {
            http,
            site: config.site.clone(),
            email: config.email.clone(),
            key: config.api_key.clone(),
        }
    }

    #[expect(clippy::expect_used)]
    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        let endpoint = self.site.join("api/v1/").and_then(|api| api.join(path));
        self.http
            .request(method, endpoint.expect("relative path"))
            .basic_auth(self.email.as_str(), Some(self.key.expose_secret()))
            .timeout(REQUEST_TIMEOUT)
    }

    pub async fn own_user(&self) -> Result<Bot, ApiError> {
        answer("own_user", self.request(Method::GET, "users/me")).await
    }

    pub async fn role_of(&self, user_id: ChatUserId) -> Result<Role, ApiError> {
        let request = self.request(Method::GET, &format!("users/{}", user_id.0));
        let found: UserEnvelope = answer("role_of", request).await?;
        Ok(role_from(found.user.role))
    }

    pub async fn members(&self) -> Result<Vec<Member>, ApiError> {
        let Members { members } = answer("members", self.request(Method::GET, "users")).await?;
        Ok(members)
    }

    pub async fn markdown_of(&self, id: MessageId) -> Result<MessageText, ApiError> {
        let request = self
            .request(Method::GET, &format!("messages/{}", id.0))
            .query(&[("apply_markdown", "false")]);
        let found: LinkedMessageEnvelope = answer("markdown_of", request).await?;
        Ok(found.message.content)
    }

    pub async fn messages_in(
        &self,
        channel: ChannelId,
        topic: &TopicName,
    ) -> Result<Vec<TopicMessage>, ApiError> {
        let narrow = serde_json::json!([
            { "operator": CHANNEL_OPERATOR, "operand": channel.0 },
            { "operator": TOPIC_OPERATOR, "operand": topic.as_str() },
        ])
        .to_string();
        let request = self.request(Method::GET, "messages").query(&[
            ("anchor", NEWEST),
            ("num_before", RECOMMENDED_BATCH_SIZE),
            ("num_after", "0"),
            ("narrow", narrow.as_str()),
            ("apply_markdown", "false"),
        ]);
        let TopicMessages { messages } = answer("messages_in", request).await?;
        Ok(messages)
    }

    pub async fn subscribe(&self, channel: &ChannelName) -> Result<(), ApiError> {
        let subscriptions = serde_json::json!([{ "name": channel.as_str() }]).to_string();
        let request = self
            .request(Method::POST, "users/me/subscriptions")
            .form(&[("subscriptions", subscriptions)]);
        answer::<IgnoredAny>("subscribe", request).await?;
        Ok(())
    }

    pub async fn channel_name(&self, id: ChannelId) -> Result<ChannelName, ApiError> {
        let request = self.request(Method::GET, &format!("streams/{}", id.0));
        let ChannelEnvelope { stream } = answer("channel_name", request).await?;
        Ok(stream.name)
    }

    pub async fn channel_named(&self, name: &ChannelName) -> Result<ChannelId, ApiError> {
        let request = self
            .request(Method::GET, "get_stream_id")
            .query(&[("stream", name.as_str())]);
        let FoundChannel { stream_id } = answer("channel_named", request).await?;
        Ok(stream_id)
    }

    pub async fn register(&self) -> Result<Queue, ApiError> {
        let request = self.request(Method::POST, "register").form(&[
            ("event_types", EVENT_TYPES),
            ("fetch_event_types", FETCHED_EVENT_TYPES),
            ("apply_markdown", "false"),
            ("all_public_streams", "true"),
        ]);
        answer("register", request).await
    }

    pub async fn events(&self, queue: &Queue) -> Result<Batch, ApiError> {
        let request = self
            .request(Method::GET, "events")
            .query(&[
                ("queue_id", queue.id.to_string()),
                ("last_event_id", queue.last_event_id.0.to_string()),
            ])
            .timeout(LONG_POLL_TIMEOUT);
        let Events { events } = answer("events", request).await?;
        let mut batch = Batch {
            last_event_id: None,
            events: Vec::new(),
        };
        for event in events {
            let Ok(numbered) = Numbered::deserialize(&event) else {
                tracing::warn!(zulip_event = %event, "zulip event without an id or type ignored");
                continue;
            };
            batch.last_event_id = batch.last_event_id.max(Some(numbered.id));
            match read_event(numbered.kind, &event) {
                Some(Ok(read)) => batch.events.push(read),
                Some(Err(error)) => {
                    tracing::warn!(error = %error, error.cause = cause_of(&error), zulip_event_id = numbered.id.0, "unreadable zulip event ignored");
                }
                None => {}
            }
        }
        Ok(batch)
    }

    pub async fn send_message(
        &self,
        conversation: &Conversation,
        message: &OutgoingMessage,
    ) -> Result<MessageId, ApiError> {
        let request = self.request(Method::POST, "messages");
        let request = match conversation {
            Conversation::Direct { user_id } => {
                let to = format!("[{}]", user_id.0);
                request.form(&[
                    ("type", "direct"),
                    ("to", to.as_str()),
                    ("content", message.markdown()),
                ])
            }
            Conversation::Topic { channel, topic } => request.form(&[
                ("type", "channel"),
                ("to", channel.as_str()),
                ("topic", topic.as_str()),
                ("content", message.markdown()),
            ]),
        };
        let SentMessage { id } = answer("send_message", request).await?;
        Ok(id)
    }

    pub async fn edit_message(
        &self,
        id: MessageId,
        message: &OutgoingMessage,
    ) -> Result<(), ApiError> {
        let request = self
            .request(Method::PATCH, &format!("messages/{}", id.0))
            .form(&[("content", message.markdown())]);
        answer::<IgnoredAny>("edit_message", request).await?;
        Ok(())
    }

    pub async fn add_reaction(&self, id: MessageId, emoji: Emoji) -> Result<(), ApiError> {
        self.change_reaction(
            "add_reaction",
            Method::POST,
            id,
            emoji,
            ErrorCode::ReactionAlreadyExists,
        )
        .await
    }

    pub async fn remove_reaction(&self, id: MessageId, emoji: Emoji) -> Result<(), ApiError> {
        self.change_reaction(
            "remove_reaction",
            Method::DELETE,
            id,
            emoji,
            ErrorCode::ReactionDoesNotExist,
        )
        .await
    }

    async fn change_reaction(
        &self,
        endpoint: &'static str,
        method: Method,
        id: MessageId,
        emoji: Emoji,
        unchanged: ErrorCode,
    ) -> Result<(), ApiError> {
        let emoji = unicode_emoji(emoji);
        let request = self
            .request(method, &format!("messages/{}/reactions", id.0))
            .form(&[
                ("emoji_name", emoji.name),
                ("emoji_code", emoji.code),
                ("reaction_type", UNICODE_EMOJI),
            ]);
        read_change(measured(ZULIP, endpoint, request.send()).await?, unchanged).await
    }
}

impl Queue {
    pub fn acknowledge(&mut self, batch: &Batch) {
        if let Some(last_event_id) = batch.last_event_id {
            self.last_event_id = self.last_event_id.max(last_event_id);
        }
    }
}

fn channel_unless_disabled<'de, D: Deserializer<'de>>(
    channel: D,
) -> Result<Option<ChannelId>, D::Error> {
    let id = i64::deserialize(channel)?;
    Ok(u64::try_from(id).ok().map(ChannelId))
}

fn read_event(
    kind: EventKind,
    event: &serde_json::Value,
) -> Option<Result<Event, serde_json::Error>> {
    match kind {
        EventKind::Message => Some(Delivery::deserialize(event).map(Event::Message)),
        EventKind::UpdateMessage => Some(Edit::deserialize(event).map(Event::Edit)),
        EventKind::RealmUser => joined(event),
        EventKind::Reaction => Some(Reaction::deserialize(event).map(Event::Reaction)),
        EventKind::Other => None,
    }
}

fn joined(event: &serde_json::Value) -> Option<Result<Event, serde_json::Error>> {
    match UserChange::deserialize(event) {
        Ok(UserChange::Add { person }) => Some(Ok(Event::Joined(person))),
        Ok(UserChange::Other) => None,
        Err(error) => Some(Err(error)),
    }
}

async fn answer<T: DeserializeOwned>(
    endpoint: &'static str,
    request: RequestBuilder,
) -> Result<T, ApiError> {
    read(measured(ZULIP, endpoint, request.send()).await?).await
}

async fn read<T: DeserializeOwned>(response: reqwest::Response) -> Result<T, ApiError> {
    let status = response.status();
    let body = response.bytes().await?;
    let unreadable = |cause| ApiError::Unreadable { status, cause };
    let envelope: Envelope = serde_json::from_slice(&body).map_err(unreadable)?;
    match envelope.result {
        Outcome::Success => serde_json::from_slice(&body).map_err(unreadable),
        Outcome::Error => Err(rejection(status, envelope)),
    }
}

async fn read_change(response: reqwest::Response, unchanged: ErrorCode) -> Result<(), ApiError> {
    let status = response.status();
    let body = response.bytes().await?;
    let envelope: Envelope =
        serde_json::from_slice(&body).map_err(|cause| ApiError::Unreadable { status, cause })?;
    match envelope.result {
        Outcome::Success => Ok(()),
        Outcome::Error if envelope.code == Some(unchanged) => Ok(()),
        Outcome::Error => Err(rejection(status, envelope)),
    }
}

fn rejection(status: StatusCode, envelope: Envelope) -> ApiError {
    match envelope.code {
        Some(ErrorCode::BadEventQueueId) => ApiError::BadEventQueue,
        _ => ApiError::Rejected {
            status,
            reason: envelope.msg,
        },
    }
}

#[cfg(test)]
mod tests;
