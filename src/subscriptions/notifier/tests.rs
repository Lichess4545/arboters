use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use kameo::actor::Spawn;
use secrecy::SecretString;
use serde_json::json;
use sqlx::PgPool;
use time::macros::datetime;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::chat::{
    ChannelName, ChatUserId, Conversation, DeliveryError, OutgoingMessage, TopicName,
};
use crate::game_monitor::{Difference, FixturesId, GameChange, MatchedFixture, http_client};
use crate::heltour::{PairingResult, league};
use crate::league_games::{Notice, Outcome};
use crate::lichess;
use crate::scheduling;
use crate::subscriptions::{Event, NewSubscription, PostgresSubscriptions, SubscriptionSource};
use crate::testing::{alice_vs_bob, fixture, tag, user_id};
use crate::zulip::{self, BotEmail, InboxConfig, ZulipMessenger};

#[derive(Clone, Debug, Default)]
struct RecordingMessenger {
    deliveries: Arc<Mutex<Vec<(Conversation, OutgoingMessage)>>>,
    unreachable: Option<Conversation>,
}

#[derive(Debug, thiserror::Error)]
#[error("unreachable")]
struct Unreachable;

impl RecordingMessenger {
    fn deliveries(&self) -> Vec<(Conversation, OutgoingMessage)> {
        self.deliveries.lock().unwrap().clone()
    }
}

impl Messenger for RecordingMessenger {
    fn send(
        &self,
        conversation: &Conversation,
        message: &OutgoingMessage,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send {
        let outcome = if self.unreachable.as_ref() == Some(conversation) {
            Err(DeliveryError {
                conversation: conversation.clone(),
                cause: Box::new(Unreachable),
            })
        } else {
            self.deliveries
                .lock()
                .unwrap()
                .push((conversation.clone(), message.clone()));
            Ok(())
        };
        std::future::ready(outcome)
    }
}

fn paired_in(league: &str, white: &str, black: &str) -> Vec<MatchedFixture> {
    vec![MatchedFixture {
        fixtures_id: FixturesId::new(1),
        league: tag(league).monitored(),
        fixture: fixture(white, black),
    }]
}

fn direct_message(user_id: u64) -> Conversation {
    Conversation::Direct {
        user_id: ChatUserId(user_id),
    }
}

fn games_topic() -> Conversation {
    Conversation::Topic {
        channel: ChannelName::try_new("chess").unwrap(),
        topic: TopicName::try_new("games").unwrap(),
    }
}

fn starts(league: &str, source: SubscriptionSource, target: Conversation) -> NewSubscription {
    NewSubscription {
        requester: ChatUserId(1),
        league: tag(league),
        source,
        event: Event::Started,
        target,
    }
}

fn of(name: &str) -> SubscriptionSource {
    SubscriptionSource::Player(user_id(name))
}

fn announced(
    targets: impl IntoIterator<Item = Conversation>,
) -> Vec<(Conversation, OutgoingMessage)> {
    let notification = render(
        &GameChange::Started(alice_vs_bob("abcd1234")),
        &lichess::Config::default().base_url,
    );
    targets
        .into_iter()
        .map(|target| (target, notification.clone()))
        .collect()
}

async fn deliveries(
    pool: PgPool,
    subscriptions: impl IntoIterator<Item = NewSubscription>,
    matched: Vec<MatchedFixture>,
    messenger: RecordingMessenger,
) -> Vec<(Conversation, OutgoingMessage)> {
    let stored = PostgresSubscriptions::new(pool);
    for subscription in subscriptions {
        stored.subscribe(subscription).await.unwrap();
    }
    let (_, events) = broadcast::channel(1);
    let notifier = Notifier::spawn((
        Notifier::new(
            stored,
            messenger.clone(),
            lichess::Config::default().base_url,
        ),
        events,
        None,
    ));
    notifier
        .ask(StreamMessage::Next(GameEvent {
            change: GameChange::Started(alice_vs_bob("abcd1234")),
            matched,
        }))
        .await
        .unwrap();
    messenger.deliveries()
}

#[sqlx::test]
async fn subscribers_of_both_players_to_the_event_receive_it_rendered(pool: PgPool) {
    let finishes = NewSubscription {
        event: Event::Finished,
        ..starts("classical", of("alice"), direct_message(9))
    };

    let delivered = deliveries(
        pool,
        [
            starts("classical", of("alice"), direct_message(7)),
            starts("classical", of("bob"), direct_message(8)),
            finishes,
        ],
        paired_in("classical", "alice", "bob"),
        RecordingMessenger::default(),
    )
    .await;

    assert_eq!(delivered, announced([direct_message(7), direct_message(8)]));
}

#[sqlx::test]
async fn a_game_is_announced_only_in_the_league_that_pairs_its_players(pool: PgPool) {
    let delivered = deliveries(
        pool,
        [
            starts("classical", of("alice"), direct_message(7)),
            starts("rapid", of("alice"), direct_message(8)),
        ],
        paired_in("rapid", "bob", "alice"),
        RecordingMessenger::default(),
    )
    .await;

    assert_eq!(delivered, announced([direct_message(8)]));
}

#[sqlx::test]
async fn a_failed_delivery_does_not_stop_delivery_to_the_remaining_targets(pool: PgPool) {
    let delivered = deliveries(
        pool,
        [
            starts("classical", of("alice"), direct_message(7)),
            starts("classical", of("alice"), direct_message(8)),
        ],
        paired_in("classical", "alice", "bob"),
        RecordingMessenger {
            unreachable: Some(direct_message(7)),
            ..RecordingMessenger::default()
        },
    )
    .await;

    assert_eq!(delivered, announced([direct_message(8)]));
}

#[sqlx::test]
async fn league_subscribers_hear_once_about_every_game_their_league_pairs(pool: PgPool) {
    let delivered = deliveries(
        pool,
        [
            starts("classical", SubscriptionSource::League, direct_message(7)),
            starts("rapid", SubscriptionSource::League, direct_message(8)),
            starts("classical", SubscriptionSource::League, games_topic()),
            starts("classical", of("alice"), games_topic()),
        ],
        paired_in("classical", "alice", "bob"),
        RecordingMessenger::default(),
    )
    .await;

    assert_eq!(delivered, announced([direct_message(7), games_topic()]));
}

#[sqlx::test]
async fn subscribers_to_scheduled_games_hear_when_a_game_of_theirs_is_scheduled(pool: PgPool) {
    let scheduled =
        |league: &str, source: SubscriptionSource, target: Conversation| NewSubscription {
            event: Event::Scheduled,
            ..starts(league, source, target)
        };
    let stored = PostgresSubscriptions::new(pool);
    for subscription in [
        scheduled("classical", of("bob"), direct_message(7)),
        scheduled("classical", SubscriptionSource::League, games_topic()),
        scheduled("rapid", of("bob"), direct_message(8)),
        starts("classical", of("bob"), direct_message(9)),
    ] {
        stored.subscribe(subscription).await.unwrap();
    }
    let messenger = RecordingMessenger::default();
    let notifier = Notifier::spawn((
        Notifier::new(
            stored,
            messenger.clone(),
            lichess::Config::default().base_url,
        ),
        broadcast::channel(1).1,
        None,
    ));
    let game = GameScheduled {
        league: tag("classical").monitored(),
        pairing: scheduling::Pairing {
            white: user_id("alice"),
            black: user_id("bob"),
        },
        at: datetime!(2026-11-11 18:00 UTC),
    };

    notifier.ask(game.clone()).await.unwrap();

    let notification = render_scheduled(&game);
    assert_eq!(
        messenger.deliveries(),
        [
            (direct_message(7), notification.clone()),
            (games_topic(), notification)
        ]
    );
}

#[sqlx::test]
async fn a_warning_reaches_starts_subscribers_and_an_outcome_finishes_subscribers(pool: PgPool) {
    let zulip = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "result": "success", "msg": "", "id": 42 })),
        )
        .mount(&zulip)
        .await;
    let stored = PostgresSubscriptions::new(pool);
    let finishes = |league: &str, source| NewSubscription {
        event: Event::Finished,
        ..starts(league, source, games_topic())
    };
    for subscription in [
        finishes("classical", SubscriptionSource::League),
        finishes("rapid", SubscriptionSource::League),
        starts("classical", SubscriptionSource::League, direct_message(7)),
    ] {
        stored.subscribe(subscription).await.unwrap();
    }
    let config = zulip::Config {
        site: zulip.uri().parse().unwrap(),
        email: BotEmail::try_new("bot@chess.zulipchat.example.com").unwrap(),
        api_key: SecretString::from("key"),
        inbox: InboxConfig::default(),
    };
    let notifier = Notifier::spawn((
        Notifier::new(
            stored,
            ZulipMessenger::new(http_client().unwrap(), &config),
            lichess::Config::default().base_url,
        ),
        broadcast::channel(1).1,
        None,
    ));
    let report = |notice| GameReport {
        game: alice_vs_bob("abcd1234"),
        league: tag("classical").monitored(),
        league_name: league::Name::try_new("Classical League").unwrap(),
        notice,
    };

    for notice in [
        Notice::Warning([Difference::WrongRatedSetting].into()),
        Notice::Outcome(Outcome::Reported(Some(PairingResult::WhiteWon))),
    ] {
        notifier
            .ask(StreamMessage::Next(report(notice)))
            .await
            .unwrap();
    }

    let sent: Vec<BTreeMap<String, String>> = zulip
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| {
            url::form_urlencoded::parse(&request.body)
                .into_owned()
                .collect()
        })
        .collect();
    let delivered: Vec<(&str, &str)> = sent
        .iter()
        .map(|form| (&*form["to"], &*form["content"]))
        .collect();
    assert_eq!(
        delivered,
        [
            (
                "[7]",
                "@_**alice** vs @_**bob** will not count for **Classical League**: it is rated. If this is your league game, abort it and play it again with the league's settings. If it is not, ignore this message: https://lichess.org/game/abcd1234"
            ),
            (
                "chess",
                "Counted for **Classical League**: @_**alice** 1-0 @_**bob**: https://lichess.org/game/abcd1234"
            ),
        ]
    );
}
