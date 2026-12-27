use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::convert::Infallible;
use std::panic::AssertUnwindSafe;

use backon::{BackoffBuilder, ExponentialBuilder};
use futures::FutureExt;
use futures::future::join_all;
use kameo::Actor;
use kameo::actor::ActorRef;
use reqwest::StatusCode;
use tokio::sync::watch;
use tokio::task::JoinHandle;

use crate::chat::{ChatUserId, Conversation, DeliveryError, FullName, OutgoingMessage};
use crate::responses::{BotName, BotStanding, ResponseBots, Tagged};
use crate::telemetry::{actor_name, cause_of};

use super::api::{Api, ApiError, Bot};
use super::config::Account;
use super::messenger::ZulipMessenger;
use super::{Config, ResponseBotsConfig};

#[derive(Clone, Debug)]
pub struct ZulipResponseBots {
    signed_in: watch::Receiver<SignedIn>,
}

#[derive(Clone, Debug, Default)]
struct SignedIn {
    main: Option<Bot>,
    messengers: HashMap<BotName, ZulipMessenger>,
    names: HashMap<ChatUserId, BotName>,
    full_names: BTreeMap<BotName, FullName>,
    pending: BTreeSet<BotName>,
}

impl SignedIn {
    fn add(&mut self, name: &BotName, bot: Bot, messenger: ZulipMessenger, main: ChatUserId) {
        self.pending.remove(name);
        if bot.id == main {
            tracing::error!(response_bot = %name, chat_user_id = bot.id.0, "a response bot is the main Zulip bot, so it is ignored");
            return;
        }
        match self.names.entry(bot.id) {
            Entry::Occupied(_) => {
                tracing::error!(response_bot = %name, chat_user_id = bot.id.0, "a response bot is the same Zulip account as another, so it is ignored");
            }
            Entry::Vacant(vacant) => {
                tracing::info!(response_bot = %name, chat_user_id = bot.id.0, "response bot signed in");
                vacant.insert(name.clone());
                self.full_names.insert(name.clone(), bot.full_name);
                self.messengers.insert(name.clone(), messenger);
            }
        }
    }

    fn named(&self, name: &FullName) -> Option<&BotName> {
        self.full_names
            .iter()
            .find(|(_, full_name)| same_name(full_name, name))
            .map(|(bot, _)| bot)
    }

    fn main_is(&self, user: ChatUserId) -> bool {
        self.main.as_ref().is_some_and(|main| main.id == user)
    }

    fn main_named(&self, name: &FullName) -> bool {
        self.main
            .as_ref()
            .is_some_and(|main| same_name(&main.full_name, name))
    }

    fn unknown(&self) -> Tagged {
        if self.pending.is_empty() {
            Tagged::NotABot
        } else {
            Tagged::SigningIn
        }
    }
}

fn same_name(full_name: &FullName, name: &FullName) -> bool {
    full_name.to_lowercase() == name.to_lowercase()
}

#[derive(Debug)]
pub struct SignIn {
    http: reqwest::Client,
    zulip: Config,
    bots: ResponseBotsConfig,
    signed_in: watch::Sender<SignedIn>,
}

impl ZulipResponseBots {
    #[must_use]
    pub fn new(http: reqwest::Client, zulip: &Config, bots: &ResponseBotsConfig) -> (Self, SignIn) {
        let (signed_in, watching) = watch::channel(SignedIn {
            pending: bots.accounts.keys().cloned().collect(),
            ..SignedIn::default()
        });
        let sign_in = SignIn {
            http,
            zulip: zulip.clone(),
            bots: bots.clone(),
            signed_in,
        };
        (
            Self {
                signed_in: watching,
            },
            sign_in,
        )
    }
}

async fn sign_in(sign_in: SignIn) {
    let SignIn {
        http,
        zulip,
        bots,
        signed_in,
    } = sign_in;
    let Some(main) = own_user(&Api::new(http.clone(), &zulip), &zulip).await else {
        tracing::error!("the main Zulip bot's key was refused, so no response bot signs in");
        signed_in.send_modify(|signed_in| signed_in.pending.clear());
        return;
    };
    signed_in.send_modify(|signed_in| signed_in.main = Some(main.clone()));
    join_all(bots.accounts.iter().map(|(name, account)| {
        let messenger = ZulipMessenger::new(http.clone(), &signed_in_as(&zulip, account));
        sign_in_bot(name, messenger, main.id, (&zulip, &signed_in))
    }))
    .await;
}

async fn sign_in_bot(
    name: &BotName,
    messenger: ZulipMessenger,
    main: ChatUserId,
    (zulip, signed_in): (&Config, &watch::Sender<SignedIn>),
) {
    if let Some(bot) = own_user(messenger.api(), zulip).await {
        signed_in.send_modify(|signed_in| signed_in.add(name, bot, messenger, main));
    } else {
        tracing::error!(response_bot = %name, "a response bot's key was refused, so it does not sign in");
        signed_in.send_modify(|signed_in| {
            signed_in.pending.remove(name);
        });
    }
}

async fn own_user(api: &Api, zulip: &Config) -> Option<Bot> {
    let mut delays = ExponentialBuilder::new()
        .with_min_delay(zulip.inbox.initial_backoff)
        .with_max_delay(zulip.inbox.max_backoff)
        .without_max_times()
        .build();
    loop {
        match api.own_user().await {
            Ok(bot) => return Some(bot),
            Err(ApiError::Rejected {
                status: StatusCode::UNAUTHORIZED,
                ..
            }) => return None,
            Err(error) => {
                let delay = delays.next().unwrap_or(zulip.inbox.max_backoff);
                tracing::warn!(error = %error, error.cause = cause_of(&error), retry_in_seconds = delay.as_secs_f64(), "could not sign a Zulip bot in");
                tokio::time::sleep(delay).await;
            }
        }
    }
}

fn signed_in_as(zulip: &Config, account: &Account) -> Config {
    Config {
        email: account.email.clone(),
        api_key: account.api_key.clone(),
        ..zulip.clone()
    }
}

#[derive(Debug)]
pub struct ResponseBotSignIn {
    signing_in: JoinHandle<()>,
}

impl Actor for ResponseBotSignIn {
    type Args = SignIn;
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        args: SignIn,
        actor_ref: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        let actor = actor_ref.downgrade();
        #[expect(
            clippy::disallowed_methods,
            reason = "an actor that needs a task for a stream or a socket owns the task's `JoinHandle` and ends the task when it stops: agents/actors/long-running-work.md"
        )]
        let signing_in = tokio::spawn(async move {
            if AssertUnwindSafe(sign_in(args))
                .catch_unwind()
                .await
                .is_err()
                && let Some(actor) = actor.upgrade()
            {
                actor.kill();
            }
        });
        std::future::ready(Ok(Self { signing_in }))
    }
}

impl Drop for ResponseBotSignIn {
    fn drop(&mut self) {
        self.signing_in.abort();
    }
}

#[derive(Debug, thiserror::Error)]
#[error("response bot `{0}` has not signed in")]
struct NotSignedIn(BotName);

impl ResponseBots for ZulipResponseBots {
    fn tagged(&self, user: ChatUserId) -> Tagged {
        let signed_in = self.signed_in.borrow();
        match signed_in.names.get(&user) {
            Some(name) => Tagged::Bot(name.clone()),
            None if signed_in.main_is(user) => Tagged::MainBot,
            None => signed_in.unknown(),
        }
    }

    fn named(&self, name: &FullName) -> Tagged {
        let signed_in = self.signed_in.borrow();
        match signed_in.named(name) {
            Some(bot) => Tagged::Bot(bot.clone()),
            None if signed_in.main_named(name) => Tagged::MainBot,
            None => signed_in.unknown(),
        }
    }

    fn signed_in(&self) -> Vec<FullName> {
        self.signed_in
            .borrow()
            .full_names
            .values()
            .cloned()
            .collect()
    }

    fn standing(&self, bot: &BotName) -> BotStanding {
        let signed_in = self.signed_in.borrow();
        if signed_in.messengers.contains_key(bot) {
            BotStanding::SignedIn
        } else if signed_in.pending.contains(bot) {
            BotStanding::SigningIn
        } else {
            BotStanding::NotConfigured
        }
    }

    async fn send_as(
        &self,
        bot: &BotName,
        conversation: &Conversation,
        message: &OutgoingMessage,
    ) -> Result<(), DeliveryError> {
        let messenger = self.signed_in.borrow().messengers.get(bot).cloned();
        match messenger {
            Some(messenger) => messenger.post(conversation, message).await.map(|_| ()),
            None => Err(DeliveryError {
                conversation: conversation.clone(),
                cause: Box::new(NotSignedIn(bot.clone())),
            }),
        }
    }
}

#[cfg(test)]
mod tests;
