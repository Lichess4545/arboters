use std::collections::BTreeSet;
use std::time::Instant as WallInstant;

use kameo::actor::Spawn;
use sqlx::PgPool;
use time::macros::datetime;
use tokio::sync::mpsc;
use url::Url;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockBuilder, MockServer, Request, Respond, ResponseTemplate};

use super::*;
use crate::game_monitor::{
    FixturesStore, NewFixtures, Period, PostgresFixturesStore, PostgresRecheckStore,
};
use crate::http_client;
use crate::lichess_api::Lichess;
use crate::testing::{Collector, alice_beat_bob, fixture, league};

const PATIENCE: Duration = Duration::from_secs(5);
const ROUND_STARTS: OffsetDateTime = datetime!(2026-11-02 18:00:00.123 UTC);
const ROUND_STARTS_MILLIS: &str = "1793642400123";
const EXPORTED_WHITE_WON: &str = r#"{"id":"g1","rated":true,"variant":"standard","speed":"classical","createdAt":1793644200000,"lastMoveAt":1793650000000,"status":"mate","players":{"white":{"user":{"name":"Alice","id":"alice"},"rating":1900},"black":{"user":{"name":"Bob","id":"bob"},"rating":1850}},"winner":"white","clock":{"initial":2700,"increment":45,"totalTime":4500}}"#;
const EXPORTED_ONGOING: &str = r#"{"id":"g2","rated":true,"variant":"standard","speed":"classical","createdAt":1793698200000,"lastMoveAt":1793698500000,"status":"started","players":{"white":{"user":{"name":"Alice","id":"alice"},"rating":1900},"black":{"user":{"name":"Bob","id":"bob"},"rating":1850}},"clock":{"initial":2700,"increment":45,"totalTime":4500}}"#;
const ONGOING_CREATED_MILLIS: &str = "1793698200000";

fn recheck_config() -> Config {
    Config {
        interval: Duration::from_hours(1),
        request_interval: Duration::from_millis(100),
        rate_limit_backoff: Duration::from_secs(1),
    }
}

fn rechecking_often() -> Config {
    Config {
        interval: Duration::from_millis(200),
        ..recheck_config()
    }
}

async fn store_round(
    pool: &PgPool,
    key: &str,
    starts: Option<OffsetDateTime>,
    games: &[Fixture],
) -> Fixtures {
    PostgresFixturesStore::new(pool.clone())
        .store(NewFixtures {
            league: league("heltour", key),
            period: Period { starts, ends: None },
            games: games.iter().cloned().collect::<BTreeSet<_>>(),
        })
        .await
        .unwrap()
}

struct Rechecking {
    rechecker: ActorRef<Rechecker<Lichess, PostgresRecheckStore>>,
    games: mpsc::UnboundedReceiver<GameState>,
}

fn start_rechecking(
    lichess: &MockServer,
    pool: &PgPool,
    active: Vec<Fixtures>,
    config: Config,
) -> Rechecking {
    let site = Url::parse(&lichess.uri()).unwrap();
    let (_, active) = watch::channel(active);
    let (handed, games) = mpsc::unbounded_channel();
    let rechecker = Rechecker::spawn(Rechecker::new(
        Lichess::new(
            http_client::new().unwrap(),
            http_client::without_redirects().unwrap(),
            &site,
            None,
        ),
        PostgresRecheckStore::new(pool.clone()),
        active,
        Collector::spawn(Collector(handed)).recipient(),
        config,
    ));
    Rechecking { rechecker, games }
}

async fn next<T>(received: &mut mpsc::UnboundedReceiver<T>) -> T {
    tokio::time::timeout(PATIENCE, received.recv())
        .await
        .unwrap()
        .unwrap()
}

fn games_of(white: &str) -> MockBuilder {
    Mock::given(method("GET")).and(path(format!("/api/games/user/{white}")))
}

fn games_between_since(white: &str, black: &str, since: &str) -> MockBuilder {
    games_of(white)
        .and(query_param("vs", black))
        .and(query_param("since", since))
}

fn lines(games: &[&str]) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_string(
        games
            .iter()
            .fold(String::new(), |body, game| body + game + "\n"),
    )
}

fn answering_at(
    arrivals: &mpsc::UnboundedSender<WallInstant>,
    status: u16,
) -> impl Respond + use<> {
    let arrivals = arrivals.clone();
    move |_: &Request| {
        arrivals.send(WallInstant::now()).unwrap();
        ResponseTemplate::new(status)
    }
}

fn noting_since(
    asked: &mpsc::UnboundedSender<String>,
    answer: ResponseTemplate,
) -> impl Respond + use<> {
    let asked = asked.clone();
    move |request: &Request| {
        let since = request
            .url
            .query_pairs()
            .find(|(name, _)| name == "since")
            .map(|(_, since)| since.into_owned())
            .unwrap();
        asked.send(since).unwrap();
        answer.clone()
    }
}

fn millis(at: OffsetDateTime) -> i128 {
    at.unix_timestamp_nanos() / 1_000_000
}

#[sqlx::test]
async fn ended_games_since_each_round_started_are_handed_to_the_monitor(pool: PgPool) {
    let lichess = MockServer::start().await;
    let unstarted = store_round(&pool, "team4545", None, &[fixture("carol", "dave")]).await;
    games_between_since(
        "carol",
        "dave",
        &millis(unstarted.played_since()).to_string(),
    )
    .respond_with(lines(&[]))
    .expect(1)
    .mount(&lichess)
    .await;
    let round = store_round(
        &pool,
        "lonewolf",
        Some(ROUND_STARTS),
        &[fixture("alice", "bob")],
    )
    .await;
    games_between_since("alice", "bob", ROUND_STARTS_MILLIS)
        .respond_with(lines(&[EXPORTED_ONGOING, EXPORTED_WHITE_WON]))
        .expect(1)
        .mount(&lichess)
        .await;

    let mut rechecking =
        start_rechecking(&lichess, &pool, vec![unstarted, round], recheck_config());

    assert_eq!(next(&mut rechecking.games).await, alice_beat_bob());
    lichess.verify().await;
}

#[sqlx::test]
async fn requests_are_spaced_by_the_request_interval(pool: PgPool) {
    let lichess = MockServer::start().await;
    let (arrived, mut arrivals) = mpsc::unbounded_channel();
    for white in ["alice", "carol", "erin"] {
        games_of(white)
            .respond_with(answering_at(&arrived, 200))
            .mount(&lichess)
            .await;
    }
    let round = store_round(
        &pool,
        "team4545",
        Some(ROUND_STARTS),
        &[
            fixture("alice", "bob"),
            fixture("carol", "dave"),
            fixture("erin", "frank"),
        ],
    )
    .await;

    let _rechecking = start_rechecking(&lichess, &pool, vec![round], recheck_config());

    let alice = next(&mut arrivals).await;
    let carol = next(&mut arrivals).await;
    let erin = next(&mut arrivals).await;
    assert!(carol - alice >= recheck_config().request_interval);
    assert!(erin - carol >= recheck_config().request_interval);
}

#[sqlx::test]
async fn only_a_429_holds_the_next_request_back_for_the_backoff(pool: PgPool) {
    let lichess = MockServer::start().await;
    let (arrived, mut arrivals) = mpsc::unbounded_channel();
    for (white, status) in [("alice", 200), ("carol", 429), ("erin", 200)] {
        games_of(white)
            .respond_with(answering_at(&arrived, status))
            .mount(&lichess)
            .await;
    }
    let round = store_round(
        &pool,
        "team4545",
        Some(ROUND_STARTS),
        &[
            fixture("alice", "bob"),
            fixture("carol", "dave"),
            fixture("erin", "frank"),
        ],
    )
    .await;

    let _rechecking = start_rechecking(&lichess, &pool, vec![round], recheck_config());

    let alice = next(&mut arrivals).await;
    let carol = next(&mut arrivals).await;
    let erin = next(&mut arrivals).await;
    assert!(carol - alice < recheck_config().rate_limit_backoff);
    assert!(erin - carol >= recheck_config().rate_limit_backoff);
}

#[sqlx::test]
async fn the_next_pass_asks_only_for_games_since_the_last_answer(pool: PgPool) {
    let lichess = MockServer::start().await;
    let (asked, mut since) = mpsc::unbounded_channel();
    games_of("alice")
        .respond_with(noting_since(&asked, lines(&[EXPORTED_WHITE_WON])))
        .mount(&lichess)
        .await;
    let round = store_round(
        &pool,
        "team4545",
        Some(ROUND_STARTS),
        &[fixture("alice", "bob")],
    )
    .await;
    let started = OffsetDateTime::now_utc();

    let _rechecking = start_rechecking(&lichess, &pool, vec![round], rechecking_often());

    assert_eq!(next(&mut since).await, ROUND_STARTS_MILLIS);
    let resumed: i128 = next(&mut since).await.parse().unwrap();
    assert!(resumed >= millis(started - RESUME_OVERLAP));
    assert!(resumed <= millis(OffsetDateTime::now_utc() - RESUME_OVERLAP));
}

#[sqlx::test]
async fn a_failed_answer_leaves_the_next_pass_asking_from_where_it_did(pool: PgPool) {
    let lichess = MockServer::start().await;
    let (asked, mut since) = mpsc::unbounded_channel();
    games_of("alice")
        .respond_with(noting_since(&asked, ResponseTemplate::new(500)))
        .up_to_n_times(1)
        .mount(&lichess)
        .await;
    games_of("alice")
        .respond_with(noting_since(&asked, lines(&[])))
        .mount(&lichess)
        .await;
    let round = store_round(
        &pool,
        "team4545",
        Some(ROUND_STARTS),
        &[fixture("alice", "bob")],
    )
    .await;

    let _rechecking = start_rechecking(&lichess, &pool, vec![round], rechecking_often());

    assert_eq!(next(&mut since).await, ROUND_STARTS_MILLIS);
    assert_eq!(next(&mut since).await, ROUND_STARTS_MILLIS);
}

#[sqlx::test]
async fn a_new_rechecker_resumes_from_the_start_of_a_game_still_being_played(pool: PgPool) {
    let lichess = MockServer::start().await;
    let (asked, mut since) = mpsc::unbounded_channel();
    games_of("alice")
        .respond_with(noting_since(&asked, lines(&[EXPORTED_ONGOING])))
        .mount(&lichess)
        .await;
    let round = store_round(
        &pool,
        "team4545",
        Some(ROUND_STARTS),
        &[fixture("alice", "bob")],
    )
    .await;
    let first = start_rechecking(&lichess, &pool, vec![round.clone()], recheck_config());
    assert_eq!(next(&mut since).await, ROUND_STARTS_MILLIS);
    first.rechecker.stop_gracefully().await.unwrap();
    first.rechecker.wait_for_shutdown().await;

    let _second = start_rechecking(&lichess, &pool, vec![round], recheck_config());

    assert_eq!(next(&mut since).await, ONGOING_CREATED_MILLIS);
}

#[sqlx::test]
async fn a_resume_point_before_the_round_started_is_passed_over(pool: PgPool) {
    let lichess = MockServer::start().await;
    let round = store_round(
        &pool,
        "team4545",
        Some(ROUND_STARTS),
        &[fixture("alice", "bob")],
    )
    .await;
    PostgresRecheckStore::new(pool.clone())
        .set_resume_point(
            &round.league,
            &fixture("alice", "bob"),
            datetime!(2026-10-26 18:00 UTC),
        )
        .await
        .unwrap();
    let (asked, mut since) = mpsc::unbounded_channel();
    games_of("alice")
        .respond_with(noting_since(&asked, lines(&[])))
        .mount(&lichess)
        .await;

    let _rechecking = start_rechecking(&lichess, &pool, vec![round], recheck_config());

    assert_eq!(next(&mut since).await, ROUND_STARTS_MILLIS);
}
