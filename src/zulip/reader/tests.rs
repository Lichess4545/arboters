use secrecy::SecretString;
use serde_json::json;
use wiremock::matchers::{body_string, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::chat::{ChannelTopic, TopicName};
use crate::game_monitor::http_client;
use crate::zulip::{BotEmail, InboxConfig};

const VISIBLE: u64 = 1234;
const CHESS: u64 = 7;

async fn reader() -> (MockServer, ZulipMessageReader) {
    let zulip = MockServer::start().await;
    let message = json!({
        "result": "success",
        "msg": "",
        "message": { "id": VISIBLE, "content": "**Good game!** :tada:", "sender_id": 11 },
    });
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/messages/{VISIBLE}")))
        .and(query_param("apply_markdown", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(message))
        .mount(&zulip)
        .await;
    let rules = json!({
        "result": "success",
        "msg": "",
        "found_newest": true,
        "found_oldest": true,
        "messages": [
            { "id": 1240, "content": "Read the **rules**.", "subject": "rules", "stream_id": CHESS, "sender_email": "mod@chess.zulipchat.example.com" },
            { "id": 1241, "content": "This topic was moved here from #**chess>regels** by @_**Mod|11**.", "subject": "rules", "stream_id": CHESS, "sender_email": "notification-bot@zulip.com" },
            { "id": 1243, "content": "The rules are pinned, says the bot.", "subject": "rules", "stream_id": CHESS, "sender_email": "bot@chess.zulipchat.example.com" },
            { "id": 1242, "content": "The rules are pinned.", "subject": "rules", "stream_id": CHESS, "sender_email": "mod@chess.zulipchat.example.com" },
        ],
    });
    Mock::given(method("GET"))
        .and(path("/api/v1/messages"))
        .and(query_param("anchor", "newest"))
        .and(query_param("num_before", "1000"))
        .and(query_param("num_after", "0"))
        .and(query_param(
            "narrow",
            r#"[{"operand":7,"operator":"channel"},{"operand":"rules","operator":"topic"}]"#,
        ))
        .and(query_param("apply_markdown", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(rules))
        .mount(&zulip)
        .await;
    let named = json!({ "result": "success", "msg": "", "stream": { "stream_id": CHESS, "name": "chess" } });
    Mock::given(method("GET"))
        .and(path(format!("/api/v1/streams/{CHESS}")))
        .respond_with(ResponseTemplate::new(200).set_body_json(named))
        .mount(&zulip)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v1/users/me/subscriptions"))
        .and(body_string(
            "subscriptions=%5B%7B%22name%22%3A%22chess%22%7D%5D",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "result": "success",
            "msg": "",
            "subscribed": {},
            "already_subscribed": { "5": ["chess"] },
        })))
        .mount(&zulip)
        .await;
    let chess = json!({ "result": "success", "msg": "", "stream_id": CHESS });
    Mock::given(method("GET"))
        .and(path("/api/v1/get_stream_id"))
        .and(query_param("stream", "chess"))
        .respond_with(ResponseTemplate::new(200).set_body_json(chess))
        .mount(&zulip)
        .await;
    let invalid = json!({ "result": "error", "msg": "Invalid message(s)", "code": "BAD_REQUEST" });
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(400).set_body_json(invalid))
        .mount(&zulip)
        .await;
    let config = Config {
        site: zulip.uri().parse().unwrap(),
        email: BotEmail::try_new("bot@chess.zulipchat.example.com").unwrap(),
        api_key: SecretString::from("key"),
        inbox: InboxConfig::default(),
    };
    (
        zulip,
        ZulipMessageReader::new(http_client().unwrap(), &config),
    )
}

#[tokio::test]
async fn a_linked_message_is_read_as_its_raw_markdown() {
    let (_zulip, reader) = reader().await;

    let markdown = reader.read(MessageId(VISIBLE)).await.unwrap();

    assert_eq!(markdown.as_str(), "**Good game!** :tada:");
}

#[tokio::test]
async fn a_message_zulip_will_not_show_the_bot_is_unreadable() {
    let (_zulip, reader) = reader().await;

    let error = reader.read(MessageId(VISIBLE + 1)).await.unwrap_err();

    assert!(matches!(error, ReadError::Unreadable), "{error:?}");
}

#[tokio::test]
async fn a_linked_topic_is_read_as_its_messages_without_zulip_s_notices_or_the_bot_s_own() {
    let (_zulip, reader) = reader().await;
    let rules = ChannelTopic {
        channel: ChannelId(CHESS),
        name: TopicName::try_new("rules").unwrap(),
    };

    let messages = reader.read_topic(&rules).await.unwrap();

    assert_eq!(
        messages
            .iter()
            .map(|message| message.as_str())
            .collect::<Vec<_>>(),
        ["Read the **rules**.", "The rules are pinned."]
    );
}

#[tokio::test]
async fn a_topic_zulip_will_not_show_the_bot_is_unreadable() {
    let (_zulip, reader) = reader().await;
    let hidden = ChannelTopic {
        channel: ChannelId(CHESS + 1),
        name: TopicName::try_new("rules").unwrap(),
    };

    let error = reader.read_topic(&hidden).await.unwrap_err();

    assert!(matches!(error, ReadError::Unreadable), "{error:?}");
}

#[tokio::test]
async fn joining_a_channel_by_name_subscribes_by_that_name_and_finds_its_id() {
    let (_zulip, reader) = reader().await;

    let joined = reader
        .join_named(&ChannelName::try_new("chess").unwrap())
        .await
        .unwrap();

    assert_eq!(joined, ChannelId(CHESS));
}

#[tokio::test]
async fn joining_a_channel_by_id_subscribes_by_its_name() {
    let (_zulip, reader) = reader().await;

    reader.join(ChannelId(CHESS)).await.unwrap();
}

#[tokio::test]
async fn a_channel_zulip_will_not_name_cannot_be_joined() {
    let (_zulip, reader) = reader().await;

    let error = reader.join(ChannelId(CHESS + 1)).await.unwrap_err();

    assert!(matches!(error, ReadError::Unreadable), "{error:?}");
}

#[tokio::test]
async fn a_channel_is_named_by_its_id() {
    let (_zulip, reader) = reader().await;

    let name = reader.channel_name(ChannelId(CHESS)).await.unwrap();

    assert_eq!(name, ChannelName::try_new("chess").unwrap());
}
