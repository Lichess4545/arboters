use std::collections::HashMap;
use std::convert::Infallible;
use std::ops::ControlFlow;

use backon::{BackoffBuilder, ExponentialBackoff, ExponentialBuilder};
use kameo::Actor;
use kameo::actor::{ActorRef, Recipient, ReplyRecipient, WeakRecipient};
use kameo::message::{Context, Message};
use tokio::task::JoinHandle;

use crate::chat::{
    ChatUser, ChatUserId, CommandReply, CommandText, Confirmation, Conversation, FullName,
    IncomingMessage, Joined, MessageId, MessageText, OutgoingMessage, Overhear, OverheardMessage,
    Revision, Role, WatchJoins,
};
use crate::telemetry::{actor_name, cause_of};

use super::api::{Api, ApiError, Bot, Delivery, Edit, Event, Flag, Person, Place};
use super::messenger::ZulipMessenger;
use super::{Config, InboxConfig};

#[derive(Debug)]
pub struct Inbox {
    api: Api,
    config: InboxConfig,
    messenger: ZulipMessenger,
    commands: ReplyRecipient<IncomingMessage, CommandReply>,
    overhearers: Vec<Recipient<OverheardMessage>>,
    join_watchers: Vec<Recipient<Joined>>,
    pending: HashMap<MessageId, Pending>,
    exchanges: HashMap<MessageId, Exchange>,
    reading: Option<JoinHandle<()>>,
}

#[derive(Debug)]
struct Pending {
    requester: ChatUserId,
    conversation: Conversation,
    confirmations: Vec<Confirmation>,
}

#[derive(Debug)]
struct Exchange {
    sender: ChatUser,
    reply_to: Conversation,
    reply: Option<MessageId>,
}

#[derive(Debug)]
pub enum Received {
    Sent(IncomingMessage),
    Edited(EditedText),
    Invalidate(MessageId),
    Confirm {
        reply: MessageId,
        sender: ChatUserId,
    },
}

#[derive(Debug)]
pub struct EditedText {
    id: MessageId,
    sender: ChatUserId,
    role: Role,
    text: CommandText,
}

#[derive(Debug)]
pub struct Overheard(OverheardMessage);

#[derive(Debug)]
pub struct Arrived(Joined);

#[derive(Debug)]
struct Destinations {
    received: WeakRecipient<Received>,
    overheard: WeakRecipient<Overheard>,
    arrived: WeakRecipient<Arrived>,
}

impl Inbox {
    #[must_use]
    pub fn new(
        http: reqwest::Client,
        config: &Config,
        messenger: ZulipMessenger,
        commands: ReplyRecipient<IncomingMessage, CommandReply>,
    ) -> Self {
        Self {
            api: Api::new(http, config),
            config: config.inbox.clone(),
            messenger,
            commands,
            overhearers: Vec::new(),
            join_watchers: Vec::new(),
            pending: HashMap::new(),
            exchanges: HashMap::new(),
            reading: None,
        }
    }

    async fn reply(&mut self, message: IncomingMessage) {
        let earlier = self
            .exchanges
            .get(&message.id)
            .and_then(|exchange| exchange.reply);
        if message.revision == Revision::Original && earlier.is_some() {
            return;
        }
        let answer = match self.commands.ask(message.clone()).await {
            Ok(answer) => answer,
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), "commands failed to take a message");
                return;
            }
        };
        let CommandReply {
            message: answer,
            confirmations,
        } = answer;
        let reply = match earlier.filter(|_| confirmations.is_empty()) {
            Some(reply) => match self.messenger.edit(&message.reply_to, reply, &answer).await {
                Ok(()) => Some(reply),
                Err(error) => {
                    tracing::warn!(error = %error, error.cause = cause_of(&error), "could not edit a reply");
                    Some(reply)
                }
            },
            None => match self.messenger.post(&message.reply_to, &answer).await {
                Ok(reply) => Some(reply),
                Err(error) => {
                    tracing::warn!(error = %error, error.cause = cause_of(&error), "could not reply to a message");
                    None
                }
            },
        };
        if let Some(reply) = reply
            && !confirmations.is_empty()
        {
            self.pending.insert(
                reply,
                Pending {
                    requester: message.sender,
                    conversation: message.reply_to.clone(),
                    confirmations,
                },
            );
        }
        self.exchanges.insert(
            message.id,
            Exchange {
                sender: ChatUser {
                    id: message.sender,
                    name: message.sender_name,
                },
                reply_to: message.reply_to,
                reply,
            },
        );
    }

    async fn invalidate(&mut self, original: MessageId) {
        let Some(exchange) = self.exchanges.get(&original) else {
            return;
        };
        let Some(reply) = exchange.reply else { return };
        if self.pending.remove(&reply).is_some() {
            let notice = OutgoingMessage::new(
                "This confirmation expired when the command was edited.".to_owned(),
            );
            if let Err(error) = self
                .messenger
                .edit(&exchange.reply_to, reply, &notice)
                .await
            {
                tracing::warn!(error = %error, "could not mark confirmation expired");
            }
        }
    }

    async fn confirm(&mut self, reply: MessageId, sender: ChatUserId) {
        if self
            .pending
            .get(&reply)
            .is_none_or(|pending| pending.requester != sender)
        {
            return;
        }
        let role = match self.api.role_of(sender).await {
            Ok(role) => role,
            Err(error) => {
                tracing::warn!(error = %error, "could not check the confirming user's role");
                return;
            }
        };
        let Some(pending) = self.pending.remove(&reply) else {
            return;
        };
        let mut results = Vec::new();
        for confirmation in pending.confirmations {
            results.push(confirmation.confirm(role).await.markdown().to_owned());
        }
        let answer = OutgoingMessage::new(results.join("\n\n"));
        if let Err(error) = self
            .messenger
            .edit(&pending.conversation, reply, &answer)
            .await
        {
            tracing::warn!(error = %error, "could not update the confirmation prompt");
        }
    }
}

impl Drop for Inbox {
    fn drop(&mut self) {
        if let Some(reading) = &self.reading {
            reading.abort();
        }
    }
}

impl Actor for Inbox {
    type Args = Self;
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        mut inbox: Self,
        actor_ref: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        let destinations = Destinations {
            received: actor_ref.clone().recipient::<Received>().downgrade(),
            overheard: actor_ref.clone().recipient::<Overheard>().downgrade(),
            arrived: actor_ref.recipient::<Arrived>().downgrade(),
        };
        #[expect(
            clippy::disallowed_methods,
            reason = "an actor that needs a task for a stream or a socket owns the task's `JoinHandle` and ends the task when it stops: agents/actors/long-running-work.md"
        )]
        let reading = tokio::spawn(read(inbox.api.clone(), inbox.config.clone(), destinations));
        inbox.reading = Some(reading);
        std::future::ready(Ok(inbox))
    }
}

impl Message<Overhear> for Inbox {
    type Reply = ();

    async fn handle(&mut self, Overhear(overhearer): Overhear, _: &mut Context<Self, Self::Reply>) {
        self.overhearers.push(overhearer);
    }
}

impl Message<Overheard> for Inbox {
    type Reply = ();

    async fn handle(&mut self, Overheard(message): Overheard, _: &mut Context<Self, Self::Reply>) {
        for overhearer in &self.overhearers {
            if let Err(error) = overhearer.tell(message.clone()).await {
                tracing::warn!(error = %error, error.cause = cause_of(&error), "overhearer failed to take a message");
            }
        }
    }
}

impl Message<WatchJoins> for Inbox {
    type Reply = ();

    async fn handle(
        &mut self,
        WatchJoins(watcher): WatchJoins,
        _: &mut Context<Self, Self::Reply>,
    ) {
        self.join_watchers.push(watcher);
    }
}

impl Message<Arrived> for Inbox {
    type Reply = ();

    async fn handle(&mut self, Arrived(joined): Arrived, _: &mut Context<Self, Self::Reply>) {
        for watcher in &self.join_watchers {
            if let Err(error) = watcher.tell(joined.clone()).await {
                tracing::warn!(error = %error, error.cause = cause_of(&error), "join watcher failed to take a user who joined");
            }
        }
    }
}

impl Message<Received> for Inbox {
    type Reply = ();

    async fn handle(&mut self, received: Received, _: &mut Context<Self, Self::Reply>) {
        let message = match received {
            Received::Invalidate(id) => return self.invalidate(id).await,
            Received::Confirm { reply, sender } => return self.confirm(reply, sender).await,
            Received::Sent(message) => message,
            Received::Edited(edited) => {
                let Some(exchange) = self
                    .exchanges
                    .get(&edited.id)
                    .filter(|exchange| exchange.sender.id == edited.sender)
                else {
                    return;
                };
                IncomingMessage {
                    id: edited.id,
                    revision: Revision::Edited,
                    sender: edited.sender,
                    sender_name: exchange.sender.name.clone(),
                    role: edited.role,
                    reply_to: exchange.reply_to.clone(),
                    text: edited.text,
                }
            }
        };
        self.reply(message).await;
    }
}

struct Retry {
    delays: ExponentialBuilder,
    upcoming: ExponentialBackoff,
    max_backoff: std::time::Duration,
}

impl Retry {
    fn new(config: &InboxConfig) -> Self {
        let delays = ExponentialBuilder::new()
            .with_min_delay(config.initial_backoff)
            .with_max_delay(config.max_backoff)
            .without_max_times();
        Self {
            delays,
            upcoming: delays.build(),
            max_backoff: config.max_backoff,
        }
    }

    fn reset(&mut self) {
        self.upcoming = self.delays.build();
    }

    async fn wait(&mut self, error: &ApiError, doing: &'static str) {
        let delay = self.upcoming.next().unwrap_or(self.max_backoff);
        tracing::warn!(error = %error, error.cause = cause_of(error), retry_in_seconds = delay.as_secs_f64(), doing, "zulip request failed");
        tokio::time::sleep(delay).await;
    }
}

async fn read(api: Api, config: InboxConfig, destinations: Destinations) {
    let mut retry = Retry::new(&config);
    let bot = loop {
        match api.own_user().await {
            Ok(bot) => break bot,
            Err(error) => retry.wait(&error, "looking up the bot user").await,
        }
    };
    retry.reset();
    loop {
        let mut queue = match api.register().await {
            Ok(queue) => queue,
            Err(error) => {
                retry.wait(&error, "registering an event queue").await;
                continue;
            }
        };
        tracing::info!(zulip_queue_id = %queue.id, "zulip event queue registered");
        loop {
            match api.events(&queue).await {
                Ok(batch) => {
                    retry.reset();
                    queue.acknowledge(&batch);
                    for event in batch.events {
                        if dispatch(&api, &bot, event, &destinations).await.is_break() {
                            return;
                        }
                    }
                }
                Err(ApiError::BadEventQueue) => {
                    tracing::info!(zulip_queue_id = %queue.id, "zulip event queue expired");
                    break;
                }
                Err(error) => retry.wait(&error, "reading events").await,
            }
        }
    }
}

enum Addressed {
    Sent {
        id: MessageId,
        sender: ChatUserId,
        sender_name: FullName,
        reply_to: Conversation,
        text: CommandText,
    },
    Edited {
        id: MessageId,
        sender: ChatUserId,
        text: CommandText,
    },
}

impl Addressed {
    const fn sender(&self) -> ChatUserId {
        match self {
            Self::Sent { sender, .. } | Self::Edited { sender, .. } => *sender,
        }
    }

    const fn text(&mut self) -> &mut CommandText {
        match self {
            Self::Sent { text, .. } | Self::Edited { text, .. } => text,
        }
    }

    fn with_role(self, role: Role) -> Received {
        match self {
            Self::Sent {
                id,
                sender,
                sender_name,
                reply_to,
                text,
            } => Received::Sent(IncomingMessage {
                id,
                revision: Revision::Original,
                sender,
                sender_name,
                role,
                reply_to,
                text,
            }),
            Self::Edited { id, sender, text } => Received::Edited(EditedText {
                id,
                sender,
                role,
                text,
            }),
        }
    }
}

async fn dispatch(
    api: &Api,
    bot: &Bot,
    event: Event,
    destinations: &Destinations,
) -> ControlFlow<()> {
    match event {
        Event::Message(delivery) => match overhear(bot, &delivery) {
            Some(message) => pass_on(Overheard(message), &destinations.overheard).await,
            None => hand_over(api, addressed(bot, delivery), &destinations.received).await,
        },
        Event::Edit(edit) => {
            if !edit.rendering_only && edit.content.is_some() {
                pass_on(
                    Received::Invalidate(edit.message_id),
                    &destinations.received,
                )
                .await?;
            }
            hand_over(api, edited(bot, edit), &destinations.received).await
        }
        Event::Reaction(reaction) if reaction.confirms() => {
            pass_on(
                Received::Confirm {
                    reply: reaction.message_id,
                    sender: reaction.user_id,
                },
                &destinations.received,
            )
            .await
        }
        Event::Reaction(_) => ControlFlow::Continue(()),
        Event::Joined(person) => welcome(person, &destinations.arrived).await,
    }
}

async fn welcome(person: Person, arrived: &WeakRecipient<Arrived>) -> ControlFlow<()> {
    let joined = Joined {
        user: ChatUser {
            id: person.user_id,
            name: person.full_name,
        },
        email: person.delivery_email,
    };
    pass_on(Arrived(joined), arrived).await
}

async fn hand_over(
    api: &Api,
    addressed: Option<Addressed>,
    inbox: &WeakRecipient<Received>,
) -> ControlFlow<()> {
    let Some(mut addressed) = addressed else {
        return ControlFlow::Continue(());
    };
    if let Some(text) = with_user_ids(api, addressed.text()).await {
        *addressed.text() = text;
    }
    let sender = addressed.sender();
    let role = match api.role_of(sender).await {
        Ok(role) => role,
        Err(error) => {
            tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = sender.0, "could not look up the sender's role; message dropped");
            return ControlFlow::Continue(());
        }
    };
    pass_on(addressed.with_role(role), inbox).await
}

async fn pass_on<M: Send + 'static>(message: M, inbox: &WeakRecipient<M>) -> ControlFlow<()> {
    let Some(inbox) = inbox.upgrade() else {
        return ControlFlow::Break(());
    };
    match inbox.tell(message).await {
        Ok(()) => ControlFlow::Continue(()),
        Err(_) => ControlFlow::Break(()),
    }
}

fn overhear(bot: &Bot, Delivery { message, flags }: &Delivery) -> Option<OverheardMessage> {
    let Place::Stream {
        display_recipient,
        subject,
    } = &message.place
    else {
        return None;
    };
    (message.sender_id != bot.id && !flags.contains(&Flag::Mentioned)).then(|| OverheardMessage {
        sender: message.sender_id,
        channel: display_recipient.clone(),
        topic: subject.clone(),
        text: MessageText::new(message.content.clone()),
    })
}

fn addressed(bot: &Bot, Delivery { message, flags }: Delivery) -> Option<Addressed> {
    let sender = message.sender_id;
    if sender == bot.id {
        return None;
    }
    let sent = |reply_to, text| Addressed::Sent {
        id: message.id,
        sender,
        sender_name: message.sender_full_name.clone(),
        reply_to,
        text,
    };
    match message.place {
        Place::Private { display_recipient } => display_recipient
            .iter()
            .all(|recipient| recipient.id == sender || recipient.id == bot.id)
            .then(|| {
                sent(
                    Conversation::Direct { user_id: sender },
                    CommandText::new(&message.content),
                )
            }),
        Place::Stream {
            display_recipient,
            subject,
        } => flags.contains(&Flag::Mentioned).then(|| {
            sent(
                Conversation::Topic {
                    channel: display_recipient,
                    topic: subject,
                },
                CommandText::new(without_mention(bot, &message.content)),
            )
        }),
    }
}

fn edited(bot: &Bot, edit: Edit) -> Option<Addressed> {
    let sender = edit.user_id.filter(|sender| *sender != bot.id)?;
    let content = edit.content.filter(|_| !edit.rendering_only)?;
    let text = match edit.stream_id {
        Some(_) if !edit.flags.contains(&Flag::Mentioned) => return None,
        Some(_) => without_mention(bot, &content),
        None => content.as_str(),
    };
    Some(Addressed::Edited {
        id: edit.message_id,
        sender,
        text: CommandText::new(text),
    })
}

async fn with_user_ids(api: &Api, text: &CommandText) -> Option<CommandText> {
    let mut unnamed = false;
    mention_ids(text, |_| {
        unnamed = true;
        None
    });
    if !unnamed {
        return None;
    }
    let members = match api.members().await {
        Ok(members) => members,
        Err(error) => {
            tracing::warn!(error = %error, error.cause = cause_of(&error), "could not look up the users a message mentions");
            return None;
        }
    };
    Some(CommandText::new(mention_ids(text, |name| {
        let name = name.trim().to_lowercase();
        let mut named = members
            .iter()
            .filter(|member| member.is_active && member.full_name.to_lowercase() == name);
        match (named.next(), named.next()) {
            (Some(member), None) => Some(member.user_id),
            _ => None,
        }
    })))
}

fn mention_ids(text: &str, mut id_of: impl FnMut(&str) -> Option<ChatUserId>) -> String {
    let mut written = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('@') {
        written.push_str(before);
        written.push('@');
        let after = after.strip_prefix('_').map_or(after, |after| {
            written.push('_');
            after
        });
        rest = after;
        let Some((name, after)) = after
            .strip_prefix("**")
            .and_then(|inside| inside.split_once("**"))
        else {
            continue;
        };
        written.push_str("**");
        written.push_str(name);
        if !name.contains('|')
            && let Some(id) = id_of(name)
        {
            written.push('|');
            written.push_str(&id.0.to_string());
        }
        written.push_str("**");
        rest = after;
    }
    written.push_str(rest);
    written
}

fn without_mention<'a>(bot: &Bot, content: &'a str) -> &'a str {
    let content = content.trim_start();
    let name = bot.full_name.as_str();
    let mention = format!("@**{name}**");
    let mention_with_id = format!("@**{name}|{}**", bot.id.0);
    content
        .strip_prefix(mention.as_str())
        .or_else(|| content.strip_prefix(mention_with_id.as_str()))
        .unwrap_or(content)
}

#[cfg(test)]
mod tests;
