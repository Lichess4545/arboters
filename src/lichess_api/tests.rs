use std::collections::BTreeMap;
use std::time::Duration;

use futures::StreamExt;
use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, USER_AGENT};
use time::macros::datetime;
use wiremock::matchers::{body_string, header, method, path, query_param};
use wiremock::{Mock, MockBuilder, MockServer, ResponseTemplate};

use super::*;
use crate::game_monitor::{FeedEvent, GameFeeds, LichessError, PlayedGames};
use crate::http_client;
use crate::lichess::{AuthorizationCode, ClientId, CodeVerifier, GameId, GameState, OAuthClient};
use crate::testing::{alice_beat_bob, user_id, user_ids};

const GAME_LINE: &str = r#"{"id":"g1","rated":true,"variant":"standard","speed":"classical","status":20,"statusName":"started","players":{"white":{"userId":"alice"},"black":{"userId":"bob"}}}"#;
const EXPORTED_WHITE_WON: &str = r#"{"id":"g1","rated":true,"variant":"standard","speed":"classical","perf":"classical","createdAt":1793644200000,"lastMoveAt":1793650000000,"status":"mate","source":"friend","players":{"white":{"user":{"name":"Alice","id":"alice"},"rating":1900,"ratingDiff":5},"black":{"user":{"name":"Bob","id":"bob"},"rating":1850,"ratingDiff":-5}},"winner":"white","clock":{"initial":2700,"increment":45,"totalTime":4500}}"#;
const INACTIVITY_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_LINE_BYTES: usize = 1024;
const TIMEOUT: Duration = Duration::from_secs(5);

async fn lichess_answering(request: Mock, token: Option<&str>) -> (MockServer, Lichess) {
    let server = MockServer::start().await;
    request.mount(&server).await;
    let site = Url::parse(&server.uri()).unwrap();
    let token = token.map(SecretString::from);
    (
        server,
        Lichess::new(
            http_client::new().unwrap(),
            http_client::without_redirects().unwrap(),
            &site,
            token,
        ),
    )
}

fn our_user_agent() -> String {
    format!(
        "arboters/{} (+https://github.com/Lichess4545/arboters)",
        env!("CARGO_PKG_VERSION")
    )
}

fn games_by_users() -> MockBuilder {
    Mock::given(method("POST")).and(path("/api/stream/games-by-users"))
}

async fn feed_streaming(body: String) -> (MockServer, <Lichess as GameFeeds>::Feed) {
    let answer = games_by_users().respond_with(ResponseTemplate::new(200).set_body_string(body));
    let (server, lichess) = lichess_answering(answer, None).await;
    let feed = lichess
        .follow(&user_ids(&["alice"]), INACTIVITY_TIMEOUT, MAX_LINE_BYTES)
        .await
        .unwrap();
    (server, feed)
}

#[tokio::test]
async fn connecting_posts_the_usernames_comma_separated_with_the_bearer_token_and_our_user_agent() {
    let request = games_by_users()
        .and(body_string("alice,bob"))
        .and(header(AUTHORIZATION, "Bearer lip_secret"))
        .and(header(USER_AGENT, our_user_agent().as_str()))
        .respond_with(ResponseTemplate::new(200));
    let (_server, lichess) = lichess_answering(request, Some("lip_secret")).await;

    let followed = lichess
        .follow(
            &user_ids(&["alice", "bob"]),
            INACTIVITY_TIMEOUT,
            MAX_LINE_BYTES,
        )
        .await;
    assert!(followed.is_ok());
}

#[tokio::test]
async fn a_429_stream_answer_is_reported_as_rate_limited() {
    let answer = games_by_users().respond_with(ResponseTemplate::new(429));
    let (_server, lichess) = lichess_answering(answer, None).await;
    assert!(matches!(
        lichess
            .follow(&user_ids(&["alice"]), INACTIVITY_TIMEOUT, MAX_LINE_BYTES)
            .await,
        Err(LichessError::RateLimited)
    ));
}

#[tokio::test]
async fn any_other_failing_stream_answer_is_reported_as_unavailable() {
    let answer = games_by_users().respond_with(ResponseTemplate::new(502));
    let (_server, lichess) = lichess_answering(answer, None).await;
    assert!(matches!(
        lichess
            .follow(&user_ids(&["alice"]), INACTIVITY_TIMEOUT, MAX_LINE_BYTES)
            .await,
        Err(LichessError::Unavailable(_))
    ));
}

#[tokio::test]
async fn a_game_line_streamed_by_lichess_is_a_game() {
    let (_server, mut feed) = feed_streaming(format!("{GAME_LINE}\n")).await;
    assert!(matches!(feed.next().await, Some(Ok(FeedEvent::Game(_)))));
}

#[tokio::test]
async fn a_blank_keepalive_line_is_a_heartbeat() {
    let (_server, mut feed) = feed_streaming("\n".to_owned()).await;
    assert!(matches!(feed.next().await, Some(Ok(FeedEvent::Heartbeat))));
}

#[tokio::test]
async fn an_undecodable_line_is_an_error() {
    let (_server, mut feed) = feed_streaming(format!("{{garbage}}\n{GAME_LINE}\n")).await;
    assert!(matches!(
        feed.next().await,
        Some(Err(LichessError::Undecodable(error))) if error.to_string() == "could not read a lichess game: {garbage}"
    ));
}

#[tokio::test]
async fn an_oversized_line_is_an_error() {
    let oversized = "x".repeat(MAX_LINE_BYTES + 1);
    let (_server, mut feed) = feed_streaming(format!("{oversized}\n{GAME_LINE}\n")).await;
    assert!(matches!(
        feed.next().await,
        Some(Err(LichessError::Undecodable(error))) if error.to_string() == format!("lichess sent a line longer than {MAX_LINE_BYTES} bytes")
    ));
}

#[tokio::test]
async fn a_stream_silent_for_the_inactivity_timeout_is_reported_inactive() {
    let silent =
        games_by_users().respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(1)));
    let (_server, lichess) = lichess_answering(silent, None).await;
    assert!(matches!(
        lichess
            .follow(
                &user_ids(&["alice"]),
                Duration::from_millis(50),
                MAX_LINE_BYTES
            )
            .await,
        Err(LichessError::Unavailable(error)) if error.to_string() == "lichess sent nothing for 50ms"
    ));
}

fn games_of_alice() -> MockBuilder {
    Mock::given(method("GET")).and(path("/api/games/user/alice"))
}

async fn games_of_alice_against_bob(lichess: &Lichess) -> Result<Vec<GameState>, LichessError> {
    lichess
        .between(
            &user_id("alice"),
            &user_id("bob"),
            datetime!(2026-11-02 18:00:00.123 UTC),
            TIMEOUT,
        )
        .await
}

#[tokio::test]
async fn a_users_finished_and_ongoing_games_against_another_are_asked_for() {
    let request = games_of_alice()
        .and(query_param("vs", "bob"))
        .and(query_param("since", "1793642400123"))
        .and(query_param("finished", "true"))
        .and(query_param("ongoing", "true"))
        .and(query_param("moves", "false"))
        .and(header(ACCEPT, "application/x-ndjson"))
        .and(header(AUTHORIZATION, "Bearer lip_secret"))
        .and(header(USER_AGENT, our_user_agent().as_str()))
        .respond_with(ResponseTemplate::new(200))
        .expect(1);
    let (_server, lichess) = lichess_answering(request, Some("lip_secret")).await;

    assert_eq!(games_of_alice_against_bob(&lichess).await.unwrap(), []);
}

#[tokio::test]
async fn each_game_of_a_user_is_a_game_state() {
    let answer = games_of_alice().respond_with(
        ResponseTemplate::new(200).set_body_string(format!("{EXPORTED_WHITE_WON}\n")),
    );
    let (_server, lichess) = lichess_answering(answer, None).await;

    assert_eq!(
        games_of_alice_against_bob(&lichess).await.unwrap(),
        [alice_beat_bob()]
    );
}

#[tokio::test]
async fn an_undecodable_game_of_a_user_is_an_error() {
    let answer = games_of_alice().respond_with(
        ResponseTemplate::new(200).set_body_string(format!("{EXPORTED_WHITE_WON}\n{{garbage}}\n")),
    );
    let (_server, lichess) = lichess_answering(answer, None).await;

    assert!(matches!(
        games_of_alice_against_bob(&lichess).await,
        Err(LichessError::Undecodable(error)) if error.to_string() == "could not read a lichess game: {garbage}"
    ));
}

#[tokio::test]
async fn a_429_games_answer_is_reported_as_rate_limited() {
    let answer = games_of_alice().respond_with(ResponseTemplate::new(429));
    let (_server, lichess) = lichess_answering(answer, None).await;

    assert!(matches!(
        games_of_alice_against_bob(&lichess).await,
        Err(LichessError::RateLimited)
    ));
}

#[tokio::test]
async fn the_token_is_tested_by_posting_it_and_lichess_answer_for_it_is_kept() {
    let request = Mock::given(method("POST"))
        .and(path("/api/token/test"))
        .and(header(CONTENT_TYPE, "text/plain"))
        .and(body_string("lip_secret"))
        .respond_with(ResponseTemplate::new(200).set_body_string(
            r#"{"lip_secret": {"userId": "arbiter", "scopes": "", "expires": null}}"#,
        ))
        .expect(1);
    let (_server, lichess) = lichess_answering(request, Some("lip_secret")).await;

    assert_eq!(
        lichess.token_test().await.unwrap(),
        [Some(TokenInfo {
            user_id: user_id("arbiter")
        })]
    );
}

#[tokio::test]
async fn without_a_token_nothing_is_tested() {
    let request = Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0);
    let (_server, lichess) = lichess_answering(request, None).await;

    assert_eq!(lichess.token_test().await.unwrap(), []);
}

fn oauth_client() -> OAuthClient {
    OAuthClient {
        id: ClientId::try_new("arboters.example.com").unwrap(),
        redirect_uri: Url::parse("https://arboters.example.com/lichess/signed-in").unwrap(),
    }
}

fn form(body: &[u8]) -> BTreeMap<String, String> {
    url::form_urlencoded::parse(body).into_owned().collect()
}

fn pairs(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
    entries
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn signing_in_sends_the_user_to_lichess_as_the_client_with_a_challenge_and_the_state() {
    let lichess = Lichess::new(
        http_client::new().unwrap(),
        http_client::without_redirects().unwrap(),
        &Url::parse("https://lichess.example.com").unwrap(),
        None,
    );

    let authorization = lichess.oauth(&oauth_client());

    let mut sent = form(authorization.url.query().unwrap().as_bytes());
    let challenge = sent.remove("code_challenge");
    assert_eq!(
        authorization.url.origin().ascii_serialization() + authorization.url.path(),
        "https://lichess.example.com/oauth"
    );
    assert!(challenge.is_some_and(|challenge| !challenge.is_empty()));
    assert_eq!(
        sent,
        pairs(&[
            ("response_type", "code"),
            ("client_id", "arboters.example.com"),
            (
                "redirect_uri",
                "https://arboters.example.com/lichess/signed-in"
            ),
            ("code_challenge_method", "S256"),
            ("state", authorization.state.as_ref()),
        ])
    );
}

#[tokio::test]
async fn a_code_exchange_does_not_follow_a_redirect() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/token"))
        .respond_with(ResponseTemplate::new(307).insert_header("Location", "/elsewhere"))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/elsewhere"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"token_type": "Bearer", "access_token": "lio_user", "expires_in": 31536000}"#,
            "application/json",
        ))
        .expect(0)
        .mount(&server)
        .await;
    let site = Url::parse(&server.uri()).unwrap();
    let lichess = Lichess::new(
        http_client::new().unwrap(),
        http_client::without_redirects().unwrap(),
        &site,
        None,
    );

    let token = lichess
        .token(
            &oauth_client(),
            &AuthorizationCode::new("liu_code"),
            &CodeVerifier::new("v1"),
        )
        .await;

    assert!(token.is_err());
}

#[tokio::test]
async fn a_code_is_exchanged_with_its_verifier_for_the_token_that_reads_the_account() {
    let server = MockServer::start().await;
    let expected = pairs(&[
        ("grant_type", "authorization_code"),
        ("code", "liu_code"),
        ("code_verifier", "v1"),
        (
            "redirect_uri",
            "https://arboters.example.com/lichess/signed-in",
        ),
        ("client_id", "arboters.example.com"),
    ]);
    Mock::given(method("POST"))
        .and(path("/api/token"))
        .and(header(USER_AGENT, our_user_agent()))
        .and(move |request: &wiremock::Request| form(&request.body) == expected)
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"token_type": "Bearer", "access_token": "lio_user", "expires_in": 31536000}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/account"))
        .and(header(AUTHORIZATION, "Bearer lio_user"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(r#"{"id": "alice", "username": "Alice"}"#),
        )
        .mount(&server)
        .await;
    let site = Url::parse(&server.uri()).unwrap();
    let lichess = Lichess::new(
        http_client::new().unwrap(),
        http_client::without_redirects().unwrap(),
        &site,
        Some("lip_bot".into()),
    );

    let token = lichess
        .token(
            &oauth_client(),
            &AuthorizationCode::new("liu_code"),
            &CodeVerifier::new("v1"),
        )
        .await
        .unwrap();

    assert_eq!(
        lichess.account(&token).await.unwrap(),
        Account {
            id: user_id("alice")
        }
    );
}

#[tokio::test]
async fn a_token_is_revoked_by_deleting_it_with_itself() {
    let request = Mock::given(method("DELETE"))
        .and(path("/api/token"))
        .and(header(AUTHORIZATION, "Bearer lio_user"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1);
    let (_server, lichess) = lichess_answering(request, Some("lip_bot")).await;
    let token = AccessToken {
        secret: SecretString::from("lio_user"),
    };

    lichess.delete_token(&token).await.unwrap();
}

#[tokio::test]
async fn a_game_is_exported_as_json_without_its_moves() {
    let request = Mock::given(method("GET"))
        .and(path("/game/export/g1"))
        .and(query_param("moves", "false"))
        .and(header(ACCEPT, "application/json"))
        .and(header(USER_AGENT, our_user_agent().as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_string(EXPORTED_WHITE_WON))
        .expect(1);
    let (_server, lichess) = lichess_answering(request, None).await;

    assert_eq!(
        lichess
            .game_export(&GameId::new("g1"), TIMEOUT)
            .await
            .unwrap(),
        alice_beat_bob()
    );
}
