use std::collections::BTreeMap;
use std::net::Ipv4Addr;
use std::time::Duration;

use kameo::Actor;
use kameo::actor::{ActorRef, Recipient, Spawn};
use kameo::message::{Context, Message};
use secrecy::SecretString;
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::{mpsc, watch};
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::accounts::{
    self, Accounts, ChatAccounts, Choice, Holder, Holding, LeagueName, LeagueSiteUser, LinkOutcome,
    NamedLeague, PageToken, PostgresAccounts, PublicUrl, Row, Rule, Slot,
};
use crate::chat::{
    ChannelName, ChatUser, ChatUserId, CommandText, Conversation, FullName, IncomingMessage,
    MessageId, MessageText, OverheardMessage, Revision, Role, TopicName,
};
use crate::commands::{Commands, Listener, PostgresConfirmations};
use crate::game_monitor::{self, Fixture, League};
use crate::heltour::{self, ActiveLeagues, Heltour, league};
use crate::http_client;
use crate::lichess::{
    Clock, Color, Game, GameId, GameState, GameStatus, Player, Speed, UserId, Variant,
};
use crate::lichess_api::Lichess;
use crate::zulip::{self, BotEmail, InboxConfig, ZulipMessenger};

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

pub fn collector<T: Send + 'static>() -> (Recipient<T>, mpsc::UnboundedReceiver<T>) {
    let (collecting, collected) = mpsc::unbounded_channel();
    (
        Collector::spawn(Collector(collecting)).recipient(),
        collected,
    )
}

pub async fn next<T>(received: &mut mpsc::UnboundedReceiver<T>) -> T {
    tokio::time::timeout(Duration::from_secs(5), received.recv())
        .await
        .unwrap()
        .unwrap()
}

pub fn named_league(source: &str, key: &str, name: &str) -> NamedLeague {
    NamedLeague {
        league: league(source, key),
        name: LeagueName::try_new(name).unwrap(),
    }
}

pub fn team4545() -> NamedLeague {
    named_league("heltour", "team4545", "Team 4545")
}

pub fn lonewolf() -> NamedLeague {
    named_league("heltour", "lonewolf", "Lone Wolf")
}

pub fn blindfold() -> NamedLeague {
    named_league("heltour", "blindfold", "Blindfold")
}

pub const ALICE: ChatUserId = ChatUserId(23);

pub fn alice() -> ChatUser {
    chat_user(ALICE, "Alice")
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

pub const OUR_USER_AGENT: &str = concat!(
    "arboters/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/Lichess4545/arboters)"
);

pub const HELTOUR_UPDATE_TIMEOUT: Duration = Duration::from_millis(500);
pub const HELTOUR_UPDATE_RETRIES: usize = 2;

pub fn heltour_at(server: &MockServer) -> Heltour {
    let config = heltour::Config {
        base_url: Url::parse(&format!("{}/api/", server.uri())).unwrap(),
        token: SecretString::from("heltour_secret"),
        update_timeout: HELTOUR_UPDATE_TIMEOUT,
        update_retries: HELTOUR_UPDATE_RETRIES,
        update_initial_backoff: Duration::from_millis(1),
    };
    Heltour::new(http_client::new().unwrap(), &config)
}

pub fn zulip_at(server: &MockServer) -> zulip::Config {
    zulip::Config {
        site: server.uri().parse().unwrap(),
        email: BotEmail::try_new("bot@chess.zulipchat.example.com").unwrap(),
        api_key: SecretString::from("key"),
        inbox: InboxConfig::default(),
    }
}

pub fn messenger_at(server: &MockServer) -> ZulipMessenger {
    ZulipMessenger::new(http_client::new().unwrap(), &zulip_at(server))
}

pub async fn zulip_accepting_messages() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "result": "success", "msg": "", "id": 42 })),
        )
        .mount(&server)
        .await;
    server
}

pub type Form = BTreeMap<String, String>;

pub fn form(body: &[u8]) -> Form {
    url::form_urlencoded::parse(body).into_owned().collect()
}

pub fn fields(pairs: &[(&str, &str)]) -> Form {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

pub fn posted_in(channel: &str, topic: &str, content: &str) -> Form {
    fields(&[
        ("type", "channel"),
        ("to", channel),
        ("topic", topic),
        ("content", content),
    ])
}

pub async fn posted_forms(server: &MockServer) -> Vec<Form> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|request| request.method.as_str() == "POST")
        .map(|request| form(&request.body))
        .collect()
}

pub fn lichess_at(site: &Url, token: Option<SecretString>) -> Lichess {
    Lichess::new(
        http_client::new().unwrap(),
        http_client::without_redirects().unwrap(),
        site,
        token,
    )
}

pub const MEMBER: ChatUserId = ChatUserId(10);
pub const MODERATOR: ChatUserId = ChatUserId(11);

pub fn direct(user_id: ChatUserId) -> Conversation {
    Conversation::Direct { user_id }
}

pub fn topic(channel: &str, topic: &str) -> Conversation {
    Conversation::Topic {
        channel: ChannelName::try_new(channel).unwrap(),
        topic: TopicName::try_new(topic).unwrap(),
    }
}

pub fn said(sender: ChatUserId, reply_to: Conversation, text: &str) -> IncomingMessage {
    IncomingMessage {
        id: MessageId(1),
        revision: Revision::Original,
        sender,
        sender_name: FullName::try_new(format!("User {}", sender.0)).unwrap(),
        role: if sender == MODERATOR {
            Role::Moderator
        } else {
            Role::Member
        },
        reply_to,
        text: CommandText::new(text),
    }
}

pub fn edited(original: &IncomingMessage, text: &str) -> IncomingMessage {
    IncomingMessage {
        revision: Revision::Edited,
        text: CommandText::new(text),
        ..original.clone()
    }
}

pub async fn reply(commands: &StartedCommands, message: IncomingMessage) -> String {
    commands.ask(message).await.unwrap().markdown().to_owned()
}

pub fn overheard(channel: &str, topic: &str, text: &str) -> OverheardMessage {
    OverheardMessage {
        sender: MEMBER,
        channel: ChannelName::try_new(channel).unwrap(),
        topic: TopicName::try_new(topic).unwrap(),
        text: MessageText::new(text.to_owned()),
    }
}

pub fn heltour_league(tag_name: &str, name: &str, time_control: Option<Clock>) -> heltour::League {
    heltour::League {
        tag: tag(tag_name),
        name: league::Name::try_new(name).unwrap(),
        time_control,
        variant: Variant::Standard,
        rated: true,
    }
}

pub fn clock(minutes: u32, increment_seconds: u32) -> Clock {
    Clock {
        initial_seconds: minutes * 60,
        increment_seconds,
    }
}

pub fn active_leagues(leagues: Vec<heltour::League>) -> watch::Receiver<ActiveLeagues> {
    watch::channel(ActiveLeagues { leagues }).1
}

pub fn public_url() -> PublicUrl {
    PublicUrl::try_new(Url::parse("https://arboters.example.com/bot/").unwrap()).unwrap()
}

pub fn accounts_config(lifetime: Duration) -> accounts::Config {
    accounts::Config {
        public_url: public_url(),
        lichess_client_id: accounts::sign_in::ClientId::try_new("arboters.example.com").unwrap(),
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
