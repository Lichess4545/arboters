use std::net::Ipv4Addr;
use std::time::Duration;

use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::message::{Context, Message};
use sqlx::PgPool;
use tokio::sync::mpsc;
use url::Url;

use crate::accounts::{
    self, Accounts, Choice, Holding, LeagueName, LinkOutcome, NamedLeague, PageToken,
    PostgresAccounts, PublicUrl, Row, Rule, Slot,
};
use crate::chat::{ChatUser, ChatUserId, FullName};
use crate::game_monitor::{self, Fixture, League};
use crate::heltour::league;
use crate::lichess::{
    self, Clock, Color, Game, GameId, GameState, GameStatus, Player, Speed, UserId, Variant,
};

pub const CLASSICAL_CLOCK: Clock = Clock {
    initial_seconds: 2700,
    increment_seconds: 45,
};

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

pub async fn rows(pool: &PgPool, chat_user: ChatUserId, open: &[NamedLeague]) -> Vec<Row> {
    PostgresAccounts::new(pool.clone())
        .rows(chat_user, open)
        .await
        .unwrap()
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
