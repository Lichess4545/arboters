use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockBuilder, MockServer, ResponseTemplate};

use super::*;
use crate::testing::{heltour_at, league_site_user, user_id};

const ALICE: ChatUserId = ChatUserId(23);
const ALICES_CHAT_ACCOUNT: &str = "/api/v2/players/alice/chat-account/";

fn alice_linked_to(status: u16, chat_user: &str) -> ResponseTemplate {
    ResponseTemplate::new(status)
        .set_body_json(json!({ "name": "Alice", "id": "alice", "chatUserId": chat_user }))
}

fn not_found() -> ResponseTemplate {
    ResponseTemplate::new(404).set_body_json(json!({ "detail": "Not found." }))
}

async fn heltour_serving(request: MockBuilder, answer: ResponseTemplate) -> (MockServer, Heltour) {
    let server = MockServer::start().await;
    request.respond_with(answer).expect(1).mount(&server).await;
    let heltour = heltour_at(&server);
    (server, heltour)
}

fn changing_alices_chat_account(http_method: &str) -> MockBuilder {
    Mock::given(method(http_method))
        .and(path(ALICES_CHAT_ACCOUNT))
        .and(body_json(json!({ "chatUserId": "23" })))
}

async fn holder_of_alice(answer: ResponseTemplate) -> Result<Holder, ChatAccountError> {
    let request = Mock::given(method("GET")).and(path(ALICES_CHAT_ACCOUNT));
    let (_server, heltour) = heltour_serving(request, answer).await;
    ChatAccounts::holder(&heltour, &user_id("alice"), ALICE).await
}

async fn claim_alice(answer: ResponseTemplate) -> Result<Holder, ChatAccountError> {
    let (_server, heltour) = heltour_serving(changing_alices_chat_account("PUT"), answer).await;
    heltour.claim(&user_id("alice"), ALICE).await
}

async fn release_alice(answer: ResponseTemplate) -> Result<(), ChatAccountError> {
    let (_server, heltour) = heltour_serving(changing_alices_chat_account("DELETE"), answer).await;
    heltour.release(&user_id("alice"), ALICE).await
}

#[tokio::test]
async fn a_holder_is_this_chat_user_only_when_it_is_their_zulip_id() {
    let this = holder_of_alice(alice_linked_to(200, "23")).await;
    let another = holder_of_alice(alice_linked_to(200, "8")).await;

    assert_eq!(this.unwrap(), Holder::ThisChatUser);
    assert_eq!(
        another.unwrap(),
        Holder::AnotherChatUser(league_site_user("8"))
    );
}

#[tokio::test]
async fn a_slack_user_id_is_read_as_an_old_slack_account() {
    for slack in ["U024BE7LH", "W012A3CDE"] {
        let holder = holder_of_alice(alice_linked_to(200, slack)).await;

        assert_eq!(
            holder.unwrap(),
            Holder::OldSlackAccount(league_site_user(slack))
        );
    }
}

#[tokio::test]
async fn a_holder_that_is_neither_a_zulip_nor_a_slack_id_is_someone_else() {
    let holder = holder_of_alice(alice_linked_to(200, "u024be7lh")).await;

    assert_eq!(
        holder.unwrap(),
        Holder::AnotherChatUser(league_site_user("u024be7lh"))
    );
}

#[tokio::test]
async fn a_player_without_a_chat_user_and_an_unknown_player_are_held_by_nobody() {
    for answer in [
        ResponseTemplate::new(200).set_body_json(json!({ "name": "Alice", "id": "alice" })),
        not_found(),
    ] {
        assert_eq!(holder_of_alice(answer).await.unwrap(), Holder::Nobody);
    }
}

#[tokio::test]
async fn claiming_answers_with_whom_heltour_links_after_it() {
    let claimed = claim_alice(alice_linked_to(200, "23")).await;
    let another = claim_alice(alice_linked_to(409, "24")).await;
    let slack = claim_alice(alice_linked_to(409, "U024BE7LH")).await;

    assert_eq!(claimed.unwrap(), Holder::ThisChatUser);
    assert_eq!(
        another.unwrap(),
        Holder::AnotherChatUser(league_site_user("24"))
    );
    assert_eq!(
        slack.unwrap(),
        Holder::OldSlackAccount(league_site_user("U024BE7LH"))
    );
}

#[tokio::test]
async fn releasing_is_done_whether_heltour_cleared_the_chat_user_held_another_or_knows_no_player() {
    for answer in [
        ResponseTemplate::new(204),
        alice_linked_to(409, "U024BE7LH"),
        not_found(),
    ] {
        release_alice(answer).await.unwrap();
    }
}

#[tokio::test]
async fn a_token_without_the_permission_fails_every_chat_account_request() {
    let forbidden = || {
        ResponseTemplate::new(403).set_body_json(json!({ "detail": "You do not have permission." }))
    };

    assert!(holder_of_alice(forbidden()).await.is_err());
    assert!(claim_alice(forbidden()).await.is_err());
    assert!(release_alice(forbidden()).await.is_err());
}
