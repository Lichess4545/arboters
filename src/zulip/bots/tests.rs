use std::time::Duration;

use kameo::actor::Spawn;
use secrecy::SecretString;
use serde_json::json;
use wiremock::matchers::{basic_auth, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::chat::{ChannelName, TopicName};
use crate::game_monitor::http_client;
use crate::zulip::config::Account;
use crate::zulip::{BotEmail, InboxConfig};

const MAIN: &str = "arboters-bot@chess.zulipchat.example.com";
const TIPS: &str = "tips-bot@chess.zulipchat.example.com";
const FLAKY: &str = "flaky-bot@chess.zulipchat.example.com";
const TIPS_ID: ChatUserId = ChatUserId(12);

async fn zulip() -> MockServer {
    let zulip = MockServer::start().await;
    for (email, key, id, name) in [
        (MAIN, "main-key", 1, "Arboters"),
        (TIPS, "tips-key", 12, "Tips"),
    ] {
        Mock::given(method("GET"))
            .and(path("/api/v1/users/me"))
            .and(basic_auth(email, key))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "result": "success",
                "msg": "",
                "user_id": id,
                "full_name": name,
            })))
            .mount(&zulip)
            .await;
    }
    Mock::given(method("GET"))
        .and(path("/api/v1/users/me"))
        .respond_with(ResponseTemplate::new(401).set_body_json(json!({
            "result": "error",
            "msg": "Invalid API key",
            "code": "INVALID_API_KEY",
        })))
        .mount(&zulip)
        .await;
    zulip
}

fn name(name: &str) -> BotName {
    BotName::try_new(name).unwrap()
}

fn full_name(name: &str) -> FullName {
    FullName::try_new(name).unwrap()
}

fn sign_in(
    zulip: &MockServer,
    accounts: &[(&str, &str, &str)],
) -> (ActorRef<ResponseBotSignIn>, ZulipResponseBots) {
    let main = Config {
        site: zulip.uri().parse().unwrap(),
        email: BotEmail::try_new(MAIN).unwrap(),
        api_key: SecretString::from("main-key"),
        inbox: InboxConfig {
            initial_backoff: Duration::from_millis(10),
            max_backoff: Duration::from_millis(10),
        },
    };
    let bots = ResponseBotsConfig {
        accounts: accounts
            .iter()
            .map(|&(name, email, key)| {
                (
                    BotName::try_new(name).unwrap(),
                    Account {
                        email: BotEmail::try_new(email).unwrap(),
                        api_key: SecretString::from(key),
                    },
                )
            })
            .collect(),
    };
    let (bots, sign_in) = ZulipResponseBots::new(http_client().unwrap(), &main, &bots);
    (ResponseBotSignIn::spawn(sign_in), bots)
}

async fn signed_in(bots: &ZulipResponseBots) {
    let mut watching = bots.signed_in.clone();
    tokio::time::timeout(
        Duration::from_secs(5),
        watching.wait_for(|signed_in| signed_in.pending.is_empty()),
    )
    .await
    .unwrap()
    .unwrap();
}

#[tokio::test]
async fn a_response_bot_signs_in_as_its_own_user_and_posts_with_its_own_key() {
    let zulip = zulip().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/messages"))
        .and(basic_auth(TIPS, "tips-key"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "result": "success",
            "msg": "",
            "id": 99,
        })))
        .expect(1)
        .mount(&zulip)
        .await;
    let (_signing_in, bots) = sign_in(&zulip, &[("tips", TIPS, "tips-key")]);

    signed_in(&bots).await;
    let games = Conversation::Topic {
        channel: ChannelName::try_new("chess").unwrap(),
        topic: TopicName::try_new("games").unwrap(),
    };
    bots.send_as(
        &name("tips"),
        &games,
        &OutgoingMessage::new("Good game!".to_owned()),
    )
    .await
    .unwrap();

    assert_eq!(bots.tagged(TIPS_ID), Tagged::Bot(name("tips")));
    assert_eq!(bots.tagged(ChatUserId(13)), Tagged::NotABot);
    assert_eq!(bots.named(&full_name("tIPS")), Tagged::Bot(name("tips")));
    assert_eq!(bots.tagged(ChatUserId(1)), Tagged::MainBot);
    assert_eq!(bots.named(&full_name("arboters")), Tagged::MainBot);
    assert_eq!(bots.signed_in(), [full_name("Tips")]);
    assert_eq!(bots.standing(&name("tips")), BotStanding::SignedIn);
    assert_eq!(bots.standing(&name("gone")), BotStanding::NotConfigured);
}

#[tokio::test]
async fn a_response_bot_that_is_the_main_bot_or_whose_key_is_refused_is_not_configured() {
    let zulip = zulip().await;
    let (_signing_in, bots) = sign_in(
        &zulip,
        &[("main", MAIN, "main-key"), ("tips", TIPS, "wrong-key")],
    );

    signed_in(&bots).await;

    assert_eq!(bots.tagged(ChatUserId(1)), Tagged::MainBot);
    assert_eq!(bots.standing(&name("main")), BotStanding::NotConfigured);
    assert_eq!(bots.standing(&name("tips")), BotStanding::NotConfigured);
}

#[tokio::test]
async fn a_response_bot_keeps_signing_in_while_zulip_fails() {
    let zulip = zulip().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/users/me"))
        .and(basic_auth(FLAKY, "flaky-key"))
        .respond_with(ResponseTemplate::new(502))
        .with_priority(1)
        .mount(&zulip)
        .await;
    let (_signing_in, bots) = sign_in(&zulip, &[("flaky", FLAKY, "flaky-key")]);

    tokio::time::timeout(Duration::from_secs(5), async {
        while zulip.received_requests().await.unwrap_or_default().len() < 4 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();

    assert_eq!(bots.standing(&name("flaky")), BotStanding::SigningIn);
    assert_eq!(bots.tagged(ChatUserId(13)), Tagged::SigningIn);
    assert_eq!(bots.named(&full_name("Flaky")), Tagged::SigningIn);
}
