use std::time::Duration;

use nutype::nutype;
use reqwest::{Method, RequestBuilder, StatusCode};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use serde::de::{DeserializeOwned, IgnoredAny};
use url::Url;

use crate::chat::{
    ChannelName, ChatUserId, Conversation, Email, FullName, MessageId, MessageText,
    OutgoingMessage, Role, TopicName,
};
use crate::telemetry::cause_of;
use crate::telemetry::metrics::measured;

use super::{BotEmail, Config};

const ZULIP: &str = "Zulip";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const LONG_POLL_TIMEOUT: Duration = Duration::from_secs(90);
const EVENT_TYPES: &str = r#"["message","update_message","realm_user","reaction"]"#;
const FETCHED_EVENT_TYPES: &str = r#"["message","update_message"]"#;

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
    emoji_code: Emoji,
}

impl Reaction {
    pub const fn confirms(&self) -> bool {
        matches!(
            (&self.op, &self.kind, &self.emoji_code),
            (ReactionOp::Add, ReactionType::Unicode, Emoji::ThumbsUp)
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
enum Emoji {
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
    pub stream_id: Option<u64>,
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

#[derive(Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
enum ErrorCode {
    BadEventQueueId,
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
struct SentMessage {
    id: MessageId,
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
}

impl Queue {
    pub fn acknowledge(&mut self, batch: &Batch) {
        if let Some(last_event_id) = batch.last_event_id {
            self.last_event_id = self.last_event_id.max(last_event_id);
        }
    }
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
    match (envelope.result, envelope.code) {
        (Outcome::Success, _) => serde_json::from_slice(&body).map_err(unreadable),
        (Outcome::Error, Some(ErrorCode::BadEventQueueId)) => Err(ApiError::BadEventQueue),
        (Outcome::Error, _) => Err(ApiError::Rejected {
            status,
            reason: envelope.msg,
        }),
    }
}

#[cfg(test)]
mod tests;
