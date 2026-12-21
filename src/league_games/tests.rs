use std::collections::BTreeMap;

use kameo::actor::Spawn;
use secrecy::SecretString;
use serde_json::json;
use time::macros::datetime;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, Request, ResponseTemplate};

use super::*;
use crate::game_monitor::http_client;
use crate::game_monitor::{FixturesId, MatchedFixture};
use crate::heltour;
use crate::lichess::{self, Clock, Game, GameId, Variant};
use crate::testing::{CLASSICAL_CLOCK, alice_vs_bob, fixture, league, tag};

const UPDATED: &str = r#"{"updated": 1, "reversed": false, "white": "alice", "black": "bob", "game_link_changed": true, "result_changed": false}"#;

type Fields = BTreeMap<String, String>;

async fn reports_of(events: Vec<GameEvent>) -> Vec<Fields> {
    let heltour = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/update_pairing/"))
        .respond_with(ResponseTemplate::new(200).set_body_string(UPDATED))
        .mount(&heltour)
        .await;
    let config = heltour::Config {
        base_url: Url::parse(&format!("{}/api/", heltour.uri())).unwrap(),
        token: SecretString::from("heltour_secret"),
    };
    let reporter = Reporter::spawn((
        Reporter::new(
            Heltour::new(http_client().unwrap(), &config),
            lichess::Config::default().base_url,
            watch::channel(ActiveLeagues::default()).1,
        ),
        broadcast::channel(1).1,
    ));
    for event in events {
        reporter.ask(StreamMessage::Next(event)).await.unwrap();
    }
    assert!(reporter.is_alive());
    let requests = heltour.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|request| request.method.as_str() == "POST")
        .map(form)
        .collect()
}

fn form(request: &Request) -> Fields {
    url::form_urlencoded::parse(&request.body)
        .into_owned()
        .collect()
}

fn fixture_in(league: &str, white: &str, black: &str) -> MatchedFixture {
    MatchedFixture {
        fixtures_id: FixturesId::new(1),
        league: tag(league).monitored(),
        fixture: fixture(white, black),
    }
}

fn started(game: Game) -> GameEvent {
    GameEvent {
        change: GameChange::Started(game),
        matched: vec![fixture_in("classical", "alice", "bob")],
    }
}

fn game() -> Game {
    Game {
        clock: Some(CLASSICAL_CLOCK),
        ..alice_vs_bob("abcd1234")
    }
}

fn game_where(change: impl FnOnce(&mut Game)) -> Game {
    let mut game = game();
    change(&mut game);
    game
}

fn decided(decision: Decision) -> GameEvent {
    finished(GameChange::Decided {
        game: game(),
        decision,
    })
}

fn void(reason: VoidReason) -> GameEvent {
    finished(GameChange::Void {
        game: game(),
        reason,
    })
}

fn finished(change: GameChange) -> GameEvent {
    GameEvent {
        change,
        matched: vec![fixture_in("classical", "alice", "bob")],
    }
}

fn report_to(league: &str, result: Option<&str>) -> Fields {
    let game_link = GameId::new("abcd1234").link(&lichess::Config::default().base_url);
    [
        ("league", league),
        ("white", "alice"),
        ("black", "bob"),
        ("game_link", game_link.as_str()),
        ("strict", "true"),
    ]
    .into_iter()
    .chain(result.map(|result| ("result", result)))
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

#[tokio::test]
async fn a_valid_start_is_reported_without_a_result() {
    assert_eq!(
        reports_of(vec![started(game())]).await,
        [report_to("classical", None)]
    );
}

#[tokio::test]
async fn a_valid_finish_reports_its_result() {
    let results = [
        (Decision::WhiteWon(Win::Checkmate), "1-0"),
        (Decision::BlackWon(Win::Resignation), "0-1"),
        (Decision::BlackWon(Win::OutOfTime), "0-1"),
        (Decision::Drawn(Draw::AgreementOrRule), "1/2-1/2"),
        (Decision::Drawn(Draw::Stalemate), "1/2-1/2"),
    ];
    for (decision, result) in results {
        assert_eq!(
            reports_of(vec![decided(decision)]).await,
            [report_to("classical", Some(result))],
            "{decision:?}"
        );
    }
}

struct Unreported(&'static str, GameEvent);

#[tokio::test]
async fn an_invalid_game_is_not_reported() {
    let clock = |initial_seconds, increment_seconds| {
        Some(Clock {
            initial_seconds,
            increment_seconds,
        })
    };
    let mut without_time_controls = started(game_where(|game| game.clock = None));
    without_time_controls.matched[0].fixture.time_control = None;
    let breaches = [
        Unreported(
            "initial time",
            started(game_where(|game| game.clock = clock(1800, 45))),
        ),
        Unreported(
            "increment",
            started(game_where(|game| game.clock = clock(2700, 30))),
        ),
        Unreported("no clock", started(game_where(|game| game.clock = None))),
        Unreported("no time controls", without_time_controls),
        Unreported("unrated", started(game_where(|game| game.rated = false))),
        Unreported(
            "variant",
            started(game_where(|game| game.variant = Variant::Chess960)),
        ),
        Unreported(
            "claimed victory",
            decided(Decision::WhiteWon(Win::VictoryClaimed)),
        ),
        Unreported(
            "cheat detected",
            decided(Decision::BlackWon(Win::CheatDetected)),
        ),
        Unreported("aborted", void(VoidReason::Aborted)),
        Unreported("never started", void(VoidReason::NeverStarted)),
        Unreported("unknown win", decided(Decision::WhiteWon(Win::Unknown))),
        Unreported("unknown draw", decided(Decision::Drawn(Draw::Unknown))),
        Unreported("player left", decided(Decision::Drawn(Draw::PlayerLeft))),
    ];
    for Unreported(name, event) in breaches {
        assert_eq!(reports_of(vec![event]).await, [], "{name}");
    }
}

#[tokio::test]
async fn every_fitting_league_gets_the_game_in_its_colors() {
    let mut unrated = fixture_in("classical", "alice", "bob");
    unrated.fixture.rated = false;
    let event = GameEvent {
        change: GameChange::Started(game()),
        matched: vec![
            unrated,
            fixture_in("rapid", "bob", "alice"),
            fixture_in("blitz", "alice", "bob"),
        ],
    };
    assert_eq!(
        reports_of(vec![event]).await,
        [report_to("rapid", None), report_to("blitz", None)]
    );
}

#[tokio::test]
async fn a_league_from_another_source_is_not_reported() {
    let event = GameEvent {
        change: GameChange::Started(game()),
        matched: vec![
            MatchedFixture {
                league: league("sheets", "rapid"),
                ..fixture_in("rapid", "alice", "bob")
            },
            fixture_in("classical", "alice", "bob"),
        ],
    };
    assert_eq!(
        reports_of(vec![event]).await,
        [report_to("classical", None)]
    );
}

const SCHEDULED: OffsetDateTime = datetime!(2026-11-11 18:00 UTC);
const DECLINED: &str = r#"{"updated": 0, "error": "result_already_set"}"#;

struct Reporting {
    reporter: ActorRef<Reporter>,
    reports: broadcast::Receiver<GameReport>,
    _heltour: MockServer,
}

impl Reporting {
    async fn start(scheduled: Option<OffsetDateTime>, answer: &str) -> Self {
        let heltour = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/update_pairing/"))
            .respond_with(ResponseTemplate::new(200).set_body_string(answer))
            .mount(&heltour)
            .await;
        let milliseconds = |at: OffsetDateTime| at.unix_timestamp() * 1000;
        Mock::given(method("GET"))
            .and(path("/api/v2/leagues/classical/rounds/"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"rounds": [{"id": 1}]})))
            .mount(&heltour)
            .await;
        let side = |id: &str| json!({"user": {"id": id}});
        let mut pairing = json!({"players": {"white": side("alice"), "black": side("bob")}});
        if let Some(scheduled) = scheduled {
            pairing["scheduledAt"] = json!(milliseconds(scheduled));
        }
        Mock::given(method("GET"))
            .and(path("/api/v2/leagues/classical/rounds/1/"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({"pairings": [pairing]})))
            .mount(&heltour)
            .await;
        let classical = heltour::League {
            tag: tag("classical"),
            name: league::Name::try_new("Classical League").unwrap(),
            time_control: Some(CLASSICAL_CLOCK),
            variant: Variant::Standard,
            rated: true,
        };
        let reporter = Reporter::new(
            crate::testing::heltour_at(&heltour),
            lichess::Config::default().base_url,
            watch::channel(ActiveLeagues {
                leagues: vec![classical],
            })
            .1,
        );
        let reports = reporter.reports();
        Self {
            reporter: Reporter::spawn((reporter, broadcast::channel(1).1)),
            reports,
            _heltour: heltour,
        }
    }

    async fn told(&mut self, change: GameChange) -> Option<Notice> {
        self.reporter
            .ask(StreamMessage::Next(finished(change)))
            .await
            .unwrap();
        let report = self.reports.try_recv().ok()?;
        assert_eq!(report.league_name.to_string(), "Classical League");
        Some(report.notice)
    }
}

fn played_at(created_at: OffsetDateTime, change: impl FnOnce(&mut Game)) -> Game {
    game_where(|game| {
        game.created_at = Some(created_at);
        change(game);
    })
}

fn unrated_at(created_at: OffsetDateTime) -> Game {
    played_at(created_at, |game| game.rated = false)
}

fn unrated() -> BTreeSet<Difference> {
    [Difference::WrongRatedSetting].into()
}

#[tokio::test]
async fn a_game_against_the_leagues_settings_near_its_scheduled_time_is_warned_at_its_start_and_not_counted_at_its_end()
 {
    let mut reports = Reporting::start(Some(SCHEDULED), UPDATED).await;
    let game = unrated_at(SCHEDULED - time::Duration::minutes(90));

    assert_eq!(
        reports.told(GameChange::Started(game.clone())).await,
        Some(Notice::Warning(unrated()))
    );
    assert_eq!(
        reports
            .told(GameChange::Decided {
                game,
                decision: Decision::WhiteWon(Win::Checkmate),
            })
            .await,
        Some(Notice::Outcome(Outcome::Invalid(Breach::Terms(unrated()))))
    );
}

#[tokio::test]
async fn a_game_against_the_leagues_settings_away_from_its_scheduled_time_or_unscheduled_is_not_told()
 {
    for (scheduled, played) in [
        (Some(SCHEDULED), SCHEDULED + time::Duration::hours(2)),
        (Some(SCHEDULED), SCHEDULED - time::Duration::hours(3)),
        (None, SCHEDULED),
    ] {
        let mut reports = Reporting::start(scheduled, UPDATED).await;
        let game = unrated_at(played);

        assert_eq!(reports.told(GameChange::Started(game.clone())).await, None);
        assert_eq!(
            reports
                .told(GameChange::Decided {
                    game,
                    decision: Decision::WhiteWon(Win::Checkmate),
                })
                .await,
            None,
            "{played}"
        );
    }
}

#[tokio::test]
async fn a_counted_or_declined_game_is_told_at_its_end_whenever_it_is_played() {
    for (answer, outcome) in [
        (UPDATED, Outcome::Reported(Some(PairingResult::WhiteWon))),
        (DECLINED, Outcome::Declined(Refusal::ResultAlreadySet)),
    ] {
        let mut reports = Reporting::start(None, answer).await;
        let game = played_at(SCHEDULED, |_| {});

        assert_eq!(reports.told(GameChange::Started(game.clone())).await, None);
        assert_eq!(
            reports
                .told(GameChange::Decided {
                    game,
                    decision: Decision::WhiteWon(Win::Checkmate),
                })
                .await,
            Some(Notice::Outcome(outcome))
        );
    }
}

#[tokio::test]
async fn a_game_asked_about_is_told_away_from_its_scheduled_time() {
    let mut reports = Reporting::start(None, UPDATED).await;
    let game = unrated_at(SCHEDULED);
    reports
        .reporter
        .ask(GameAsked(game.id.clone()))
        .await
        .unwrap();

    assert_eq!(
        reports.told(GameChange::Started(game.clone())).await,
        Some(Notice::Warning(unrated()))
    );
    assert_eq!(
        reports
            .told(GameChange::Decided {
                game: game.clone(),
                decision: Decision::WhiteWon(Win::Checkmate),
            })
            .await,
        Some(Notice::Outcome(Outcome::Invalid(Breach::Terms(unrated()))))
    );
}
