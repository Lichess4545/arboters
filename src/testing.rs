use std::net::Ipv4Addr;
use std::time::Duration;

use kameo::Actor;
use kameo::actor::{ActorRef, Recipient, Spawn};
use kameo::message::{Context, Message};
use sqlx::PgPool;
use tokio::sync::mpsc;
use url::Url;

use crate::accounts::{
    self, Accounts, ChatAccounts, Choice, Holder, Holding, LeagueName, LeagueSiteUser, LinkOutcome,
    NamedLeague, PageToken, PostgresAccounts, PublicUrl, Row, Rule, Slot,
};
use crate::chat::{ChatUser, ChatUserId, FullName};
use crate::commands::{Commands, Listener, PostgresConfirmations};
use crate::game_monitor::{self, Fixture, League};
use crate::heltour::{self, Heltour, league};
use crate::lichess::{
    self, Clock, Color, Game, GameId, GameState, GameStatus, Player, Speed, UserId, Variant,
};

pub const CLASSICAL_CLOCK: Clock = Clock {
    initial_seconds: 2700,
    increment_seconds: 45,
};

pub type StartedCommands = ActorRef<Commands<PostgresConfirmations>>;

pub fn commands(listeners: Vec<Listener>, pool: PgPool) -> StartedCommands {
    Commands::spawn(Commands::new(
        listeners,
        PostgresConfirmations::new(pool),
        Duration::from_hours(1),
    ))
}

pub fn user_id(name: &str) -> UserId {
    UserId::try_new(name).unwrap()
}

pub fn user_ids(names: &[&str]) -> Vec<UserId> {
    names.iter().map(|name| user_id(name)).collect()
}

pub fn tag(league: &str) -> league::Tag {
    league::Tag::try_new(league).unwrap()
}

pub fn league(source: &str, key: &str) -> League {
    League {
        source: game_monitor::league::Source::new(source),
        key: game_monitor::league::Key::new(key),
    }
}

pub fn player(name: &str) -> Player {
    Player {
        user_id: user_id(name),
        rating: None,
    }
}

pub fn alice_vs_bob(id: &str) -> Game {
    Game {
        id: GameId::new(id),
        white: player("alice"),
        black: player("bob"),
        speed: Speed::Classical,
        rated: true,
        variant: Variant::Standard,
        clock: None,
        created_at: None,
    }
}

pub fn alice_beat_bob() -> GameState {
    let rated = |name, rating| Player {
        rating: Some(rating),
        ..player(name)
    };
    GameState {
        game: Game {
            white: rated("alice", 1900),
            black: rated("bob", 1850),
            clock: Some(CLASSICAL_CLOCK),
            created_at: Some(time::macros::datetime!(2026-11-02 18:30 UTC)),
            ..alice_vs_bob("g1")
        },
        status: GameStatus::Mate {
            winner: Color::White,
        },
    }
}

pub fn fixture(white: &str, black: &str) -> Fixture {
    Fixture {
        white: user_id(white),
        black: user_id(black),
        time_control: Some(CLASSICAL_CLOCK),
        variant: Variant::Standard,
        rated: true,
    }
}

pub struct Collector<T>(pub mpsc::UnboundedSender<T>);

impl<T: Send + 'static> Actor for Collector<T> {
    type Args = Self;
    type Error = std::convert::Infallible;

    fn on_start(
        collector: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(collector))
    }
}

impl<T: Send + 'static> Message<T> for Collector<T> {
    type Reply = ();

    async fn handle(&mut self, collected: T, _: &mut Context<Self, Self::Reply>) {
        self.0.send(collected).unwrap();
    }
}

pub struct Collected<T: Send + 'static> {
    collector: ActorRef<Collector<T>>,
    received: mpsc::UnboundedReceiver<T>,
}

impl<T: Send + 'static> Collected<T> {
    pub fn start() -> Self {
        let (collecting, received) = mpsc::unbounded_channel();
        Self {
            collector: Collector::spawn(Collector(collecting)),
            received,
        }
    }

    pub fn recipient(&self) -> Recipient<T> {
        self.collector.clone().recipient()
    }

    pub async fn all(mut self) -> Vec<T> {
        self.collector.stop_gracefully().await.unwrap();
        self.collector.wait_for_shutdown().await;
        let mut all = Vec::new();
        while let Ok(collected) = self.received.try_recv() {
            all.push(collected);
        }
        all
    }
}

pub fn named_league(source: &str, key: &str, name: &str) -> NamedLeague {
    NamedLeague {
        league: league(source, key),
        name: LeagueName::try_new(name).unwrap(),
    }
}

pub async fn link(
    pool: &PgPool,
    chat_user: ChatUserId,
    slot: &Slot,
    account: &str,
    open: &[NamedLeague],
) -> LinkOutcome {
    PostgresAccounts::new(pool.clone())
        .link(chat_user, slot, &Choice::SignedInAs(user_id(account)), open)
        .await
        .unwrap()
}

#[derive(Clone, Copy, Debug)]
pub enum LeagueSite {
    Empty,
    Linked,
    LinkedToAnother,
    OldSlackAccount,
    Unreachable,
}

#[derive(Debug, thiserror::Error)]
#[error("the league site is unreachable")]
pub struct Unreachable;

pub fn league_site_user(id: &str) -> LeagueSiteUser {
    LeagueSiteUser::try_new(id).unwrap()
}

impl LeagueSite {
    fn answer(self) -> Result<Holder, Unreachable> {
        match self {
            Self::Empty => Ok(Holder::Nobody),
            Self::Linked => Ok(Holder::ThisChatUser),
            Self::LinkedToAnother => Ok(Holder::AnotherChatUser(league_site_user("24"))),
            Self::OldSlackAccount => Ok(Holder::OldSlackAccount(league_site_user("U024BE7LH"))),
            Self::Unreachable => Err(Unreachable),
        }
    }

    fn answer_to_claim(self) -> Result<Holder, Unreachable> {
        match self {
            Self::Empty => Ok(Holder::ThisChatUser),
            held => held.answer(),
        }
    }
}

impl ChatAccounts for LeagueSite {
    type Error = Unreachable;

    fn holder(
        &self,
        _: &UserId,
        _: ChatUserId,
    ) -> impl Future<Output = Result<Holder, Unreachable>> + Send {
        std::future::ready(self.answer())
    }

    fn claim(
        &self,
        _: &UserId,
        _: ChatUserId,
    ) -> impl Future<Output = Result<Holder, Unreachable>> + Send {
        std::future::ready(self.answer_to_claim())
    }

    fn release(
        &self,
        _: &UserId,
        _: ChatUserId,
    ) -> impl Future<Output = Result<(), Unreachable>> + Send {
        std::future::ready(self.answer().map(drop))
    }

    fn linked_to(
        &self,
        _: ChatUserId,
    ) -> impl Future<Output = Result<Vec<UserId>, Unreachable>> + Send {
        std::future::ready(self.answer().map(|_| Vec::new()))
    }
}

pub async fn rows(pool: &PgPool, chat_user: ChatUserId, open: &[NamedLeague]) -> Vec<Row> {
    let accounts = PostgresAccounts::new(pool.clone());
    let rules = accounts.rules().await.unwrap();
    accounts.links(chat_user).await.unwrap().rows(&rules, open)
}

pub async fn shared_account(pool: &PgPool, chat_user: ChatUserId) -> Option<UserId> {
    match rows(pool, chat_user, &[]).await.first()?.holding() {
        Holding::Linked { account, .. } => Some(account.clone()),
        Holding::Empty { .. } => None,
    }
}

pub async fn set_rule(pool: &PgPool, league: &League, rule: Rule) {
    PostgresAccounts::new(pool.clone())
        .set_rule(league, rule)
        .await
        .unwrap();
}

pub const HELTOUR_UPDATE_TIMEOUT: Duration = Duration::from_millis(500);
pub const HELTOUR_UPDATE_RETRIES: usize = 2;

pub fn heltour_at(server: &wiremock::MockServer) -> Heltour {
    let config = heltour::Config {
        base_url: Url::parse(&format!("{}/api/", server.uri())).unwrap(),
        token: secrecy::SecretString::from("heltour_secret"),
        update_timeout: HELTOUR_UPDATE_TIMEOUT,
        update_retries: HELTOUR_UPDATE_RETRIES,
        update_initial_backoff: Duration::from_millis(1),
    };
    Heltour::new(game_monitor::http_client().unwrap(), &config)
}

pub fn public_url() -> PublicUrl {
    PublicUrl::try_new(Url::parse("https://arboters.example.com/bot/").unwrap()).unwrap()
}

pub fn accounts_config(lifetime: Duration) -> accounts::Config {
    accounts::Config {
        public_url: public_url(),
        lichess_client_id: lichess::ClientId::try_new("arboters.example.com").unwrap(),
        link_lifetime: lifetime,
        host: Ipv4Addr::LOCALHOST.into(),
        port: 0,
    }
}

pub fn chat_user(id: ChatUserId, name: &str) -> ChatUser {
    ChatUser {
        id,
        name: FullName::try_new(name).unwrap(),
    }
}

pub async fn page_owner(pool: &PgPool, text: &str) -> Option<ChatUser> {
    let pages = public_url().join("accounts/");
    let (_, after) = text.split_once(pages.as_str())?;
    let token: String = after
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    PostgresAccounts::new(pool.clone())
        .page_owner(&PageToken::new(token))
        .await
        .unwrap()
}
