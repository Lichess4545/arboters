use serde_json::{Value, json};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockBuilder, MockServer, ResponseTemplate};

use super::*;
use crate::testing::{heltour_at, user_id};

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

const ALICE: ChatUserId = ChatUserId(23);
const ALICES_CHAT_ACCOUNT: &str = "/api/v2/players/alice/chat-account/";

fn alice_linked_to(status: u16, chat_user: &str) -> ResponseTemplate {
    ResponseTemplate::new(status)
        .set_body_json(json!({ "name": "Alice", "id": "alice", "chatUserId": chat_user }))
}

fn changing_alices_chat_account(http_method: &str) -> MockBuilder {
    Mock::given(method(http_method))
        .and(path(ALICES_CHAT_ACCOUNT))
        .and(body_json(json!({ "chatUserId": "23" })))
}

async fn chat_user_of_alice(
    answer: ResponseTemplate,
) -> Result<Option<ChatUserId>, ChatAccountError> {
    let request = Mock::given(method("GET")).and(path(ALICES_CHAT_ACCOUNT));
    let (_server, heltour) = heltour_serving(request, answer).await;
    heltour.chat_user_of(&user_id("alice")).await
}

async fn link_alice(answer: ResponseTemplate) -> Result<ChatUserId, ChatAccountError> {
    let (_server, heltour) = heltour_serving(changing_alices_chat_account("PUT"), answer).await;
    heltour.link_chat_user(&user_id("alice"), ALICE).await
}

async fn unlink_alice(answer: ResponseTemplate) -> Result<(), ChatAccountError> {
    let (_server, heltour) = heltour_serving(changing_alices_chat_account("DELETE"), answer).await;
    heltour.unlink_chat_user(&user_id("alice"), ALICE).await
}

#[tokio::test]
async fn a_player_linked_to_a_chat_user_is_read_as_held_by_them() {
    let holder = chat_user_of_alice(alice_linked_to(200, "8")).await;

    assert_eq!(holder.unwrap(), Some(ChatUserId(8)));
}

#[tokio::test]
async fn a_player_without_a_chat_user_and_an_unknown_player_are_held_by_no_one() {
    for answer in [
        ResponseTemplate::new(200).set_body_json(json!({ "name": "Alice", "id": "alice" })),
        ResponseTemplate::new(404).set_body_json(json!({ "detail": "Not found." })),
    ] {
        assert_eq!(chat_user_of_alice(answer).await.unwrap(), None);
    }
}

#[tokio::test]
async fn linking_answers_with_the_chat_user_heltour_links_after_it() {
    let linked = link_alice(alice_linked_to(200, "23")).await;
    let held = link_alice(alice_linked_to(409, "24")).await;

    assert_eq!((linked.unwrap(), held.unwrap()), (ALICE, ChatUserId(24)));
}

#[tokio::test]
async fn unlinking_is_done_whether_heltour_cleared_the_chat_user_held_another_or_knows_no_player() {
    for answer in [
        ResponseTemplate::new(204),
        alice_linked_to(409, "24"),
        ResponseTemplate::new(404).set_body_json(json!({ "detail": "Not found." })),
    ] {
        unlink_alice(answer).await.unwrap();
    }
}

#[tokio::test]
async fn a_token_without_the_permission_fails_every_chat_account_request() {
    let forbidden = || {
        ResponseTemplate::new(403).set_body_json(json!({ "detail": "You do not have permission." }))
    };

    assert!(chat_user_of_alice(forbidden()).await.is_err());
    assert!(link_alice(forbidden()).await.is_err());
    assert!(unlink_alice(forbidden()).await.is_err());
}
