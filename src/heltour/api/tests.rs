use serde_json::{Value, json};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockBuilder, MockServer, ResponseTemplate};

use super::*;
use crate::testing::{HELTOUR_UPDATE_RETRIES, HELTOUR_UPDATE_TIMEOUT, heltour_at, tag, user_id};

const UPDATED: &str = r#"{"updated": 1, "reversed": false, "white": "alice", "black": "bob", "game_link_changed": true, "result_changed": false}"#;
const RESULT_ALREADY_SET: &str = r#"{"updated": 0, "error": "result_already_set"}"#;

async fn heltour_answering(answer: ResponseTemplate) -> (MockServer, Heltour) {
    let request = Mock::given(method("POST"))
        .and(path("/api/v2/players/by-email/"))
        .and(body_json(json!({ "email": "alice@example.com" })));
    heltour_serving(request, answer).await
}

async fn heltour_serving(request: MockBuilder, answer: ResponseTemplate) -> (MockServer, Heltour) {
    let server = MockServer::start().await;
    request.respond_with(answer).expect(1).mount(&server).await;
    let heltour = heltour_at(&server);
    (server, heltour)
}

async fn player_with_alices_email(
    status: u16,
    body: Value,
) -> Result<Option<lichess::UserId>, FindPlayerError> {
    let (_server, heltour) =
        heltour_answering(ResponseTemplate::new(status).set_body_json(body)).await;
    heltour
        .player_with_email(&Email::try_new("alice@example.com").unwrap())
        .await
}

#[tokio::test]
async fn the_player_with_the_email_is_found_by_their_lichess_id() {
    let found = player_with_alices_email(200, json!({ "name": "Alice", "id": "alice" })).await;

    assert_eq!(found.unwrap(), Some(user_id("alice")));
}

#[tokio::test]
async fn an_email_no_player_has_finds_no_one() {
    let found = player_with_alices_email(404, json!({ "detail": "Not found." })).await;

    assert_eq!(found.unwrap(), None);
}

#[tokio::test]
async fn an_email_more_than_one_player_has_is_ambiguous() {
    let found =
        player_with_alices_email(409, json!({ "detail": "More than one record matches." })).await;

    assert!(matches!(found, Err(FindPlayerError::Ambiguous)));
}

#[tokio::test]
async fn an_email_heltour_rejects_is_not_an_email() {
    let found =
        player_with_alices_email(400, json!({ "email": ["Enter a valid email address."] })).await;

    assert!(matches!(found, Err(FindPlayerError::NotAnEmail)));
}

#[tokio::test]
async fn a_token_without_the_permission_is_a_failed_request_not_an_unknown_player() {
    let found =
        player_with_alices_email(403, json!({ "detail": "You do not have permission." })).await;

    assert!(
        matches!(found, Err(FindPlayerError::Request(error)) if error.status() == Some(StatusCode::FORBIDDEN))
    );
}

fn update_of_alice_vs_bob() -> PairingUpdate {
    PairingUpdate {
        league: tag("classical"),
        white: user_id("alice"),
        black: user_id("bob"),
        game_link: Url::parse("https://lichess.org/abcd1234").unwrap(),
        result: Some(PairingResult::WhiteWon),
    }
}

fn update_pairing_answering(answer: ResponseTemplate) -> Mock {
    Mock::given(method("POST"))
        .and(path("/api/update_pairing/"))
        .respond_with(answer)
}

fn too_late() -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_string(UPDATED)
        .set_delay(HELTOUR_UPDATE_TIMEOUT * 4)
}

#[tokio::test]
async fn an_update_is_retried_after_a_server_error_or_a_timeout_until_heltour_takes_it() {
    let server = MockServer::start().await;
    for answer in [ResponseTemplate::new(503), too_late()] {
        update_pairing_answering(answer)
            .up_to_n_times(1)
            .expect(1)
            .mount(&server)
            .await;
    }
    update_pairing_answering(ResponseTemplate::new(200).set_body_string(UPDATED))
        .expect(1)
        .mount(&server)
        .await;

    let updated = heltour_at(&server)
        .update_pairing(&update_of_alice_vs_bob())
        .await;

    assert!(updated.is_ok(), "{updated:?}");
}

#[tokio::test]
async fn a_refusal_or_a_client_error_is_not_retried() {
    for answer in [
        ResponseTemplate::new(200).set_body_string(RESULT_ALREADY_SET),
        ResponseTemplate::new(404),
    ] {
        let server = MockServer::start().await;
        update_pairing_answering(answer)
            .expect(1)
            .mount(&server)
            .await;

        let updated = heltour_at(&server)
            .update_pairing(&update_of_alice_vs_bob())
            .await;

        assert!(updated.is_err());
    }
}

#[tokio::test]
async fn an_update_gives_up_after_its_retries() {
    let server = MockServer::start().await;
    update_pairing_answering(ResponseTemplate::new(503))
        .expect(1 + HELTOUR_UPDATE_RETRIES as u64)
        .mount(&server)
        .await;

    let updated = heltour_at(&server)
        .update_pairing(&update_of_alice_vs_bob())
        .await;

    assert!(
        matches!(updated, Err(UpdatePairingError::Request(error)) if error.status() == Some(StatusCode::SERVICE_UNAVAILABLE))
    );
}
