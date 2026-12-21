use std::collections::BTreeMap;

use secrecy::SecretString;
use serde_json::{Value, json};
use wiremock::matchers::path;
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::game_monitor::http_client;
use crate::zulip::{BotEmail, Config, InboxConfig};

const REACTIONS: &str = "/api/v1/messages/4545/reactions";

async fn zulip_replying(status: u16, reply: Value) -> (MockServer, ZulipMessenger) {
    let server = MockServer::start().await;
    Mock::given(path(REACTIONS))
        .respond_with(ResponseTemplate::new(status).set_body_json(reply))
        .mount(&server)
        .await;
    let config = Config {
        site: server.uri().parse().unwrap(),
        email: BotEmail::try_new("bot@chess.zulipchat.example.com").unwrap(),
        api_key: SecretString::from("key"),
        inbox: InboxConfig::default(),
    };
    let messenger = ZulipMessenger::new(http_client().unwrap(), &config);
    (server, messenger)
}

fn refusal(code: &str) -> Value {
    json!({ "result": "error", "msg": "refused", "code": code })
}

async fn only_request(server: &MockServer) -> (String, BTreeMap<String, String>) {
    let requests = server.received_requests().await.unwrap();
    let [request] = requests.as_slice() else {
        panic!("expected one request, got {requests:?}");
    };
    let form = url::form_urlencoded::parse(&request.body)
        .into_owned()
        .collect();
    (request.method.to_string(), form)
}

fn hourglass() -> BTreeMap<String, String> {
    [
        ("emoji_name", "time_ticking"),
        ("emoji_code", "23f3"),
        ("reaction_type", "unicode_emoji"),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

#[tokio::test]
async fn a_reaction_is_added_by_its_zulip_name_and_unicode_code() {
    let (server, messenger) = zulip_replying(200, json!({ "result": "success", "msg": "" })).await;

    messenger
        .react(MessageId(4545), Emoji::Hourglass)
        .await
        .unwrap();

    assert_eq!(
        only_request(&server).await,
        ("POST".to_owned(), hourglass())
    );
}

#[tokio::test]
async fn a_reaction_zulip_already_has_counts_as_added() {
    let (_server, messenger) = zulip_replying(400, refusal("REACTION_ALREADY_EXISTS")).await;

    messenger
        .react(MessageId(4545), Emoji::Hourglass)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_reaction_is_removed_by_its_zulip_name_and_unicode_code_and_one_zulip_does_not_have_counts_as_removed()
 {
    let (server, messenger) = zulip_replying(400, refusal("REACTION_DOES_NOT_EXIST")).await;

    messenger
        .unreact(MessageId(4545), Emoji::Hourglass)
        .await
        .unwrap();

    assert_eq!(
        only_request(&server).await,
        ("DELETE".to_owned(), hourglass())
    );
}

#[tokio::test]
async fn any_other_refusal_is_a_failed_reaction() {
    let (_server, messenger) = zulip_replying(400, refusal("BAD_REQUEST")).await;

    let error = messenger
        .react(MessageId(4545), Emoji::Hourglass)
        .await
        .unwrap_err();

    assert_eq!(error.message, MessageId(4545));
}
