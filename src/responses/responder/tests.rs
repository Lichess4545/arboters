use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use kameo::actor::Spawn;
use rand::SeedableRng;
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::mpsc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::chat::{ChannelName, ChatUserId, MessageId, MessageText, TopicName};
use crate::http_client;
use crate::responses::PostgresResponses;
use crate::responses::model::NewResponse;
use crate::responses::phrase::{Matching, Phrase};
use crate::testing::{Collector, zulip_at};
use crate::zulip::ZulipMessenger;

const MEMBER: ChatUserId = ChatUserId(10);
const MODERATOR: ChatUserId = ChatUserId(11);

type Form = BTreeMap<String, String>;

struct Chat {
    responder: ActorRef<Responder<PostgresResponses, ZulipMessenger>>,
    responses: PostgresResponses,
    zulip: MockServer,
}

fn posted(channel: &str, topic: &str, content: &str) -> Form {
    [
        ("type", "channel"),
        ("to", channel),
        ("topic", topic),
        ("content", content),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_owned(), value.to_owned()))
    .collect()
}

async fn zulip_accepting_messages() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/messages"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "result": "success", "msg": "", "id": 42 })),
        )
        .mount(&server)
        .await;
    server
}

impl Chat {
    async fn start(pool: PgPool, cooldown: Duration) -> Self {
        let responses = PostgresResponses::new(pool);
        let zulip = zulip_accepting_messages().await;
        let (watches, mut watching) = mpsc::unbounded_channel();
        let inbox = Collector::spawn(Collector(watches));
        let responder = Responder::spawn((
            Responder::new(
                responses.clone(),
                ZulipMessenger::new(http_client::new().unwrap(), &zulip_at(&zulip)),
                &Config { cooldown },
                StdRng::seed_from_u64(4545),
            ),
            inbox.recipient::<Overhear>(),
        ));
        watching.recv().await.unwrap();
        Self {
            responder,
            responses,
            zulip,
        }
    }

    async fn save(&self, phrase: &str, source: u64, markdown: &str) {
        self.save_matching(phrase, Matching::AnyCase, source, markdown)
            .await;
    }

    async fn save_exact(&self, phrase: &str, source: u64, markdown: &str) {
        self.save_matching(phrase, Matching::ExactCase, source, markdown)
            .await;
    }

    async fn save_matching(&self, phrase: &str, matching: Matching, source: u64, markdown: &str) {
        self.responses
            .add(NewResponse {
                phrase: Phrase::try_new(phrase).unwrap(),
                matching,
                markdown: MessageText::new(markdown.to_owned()),
                source: MessageId(source),
                added_by: MODERATOR,
            })
            .await
            .unwrap();
    }

    async fn say(&self, channel: &str, topic: &str, text: &str) {
        self.responder
            .ask(OverheardMessage {
                sender: MEMBER,
                channel: ChannelName::try_new(channel).unwrap(),
                topic: TopicName::try_new(topic).unwrap(),
                text: MessageText::new(text.to_owned()),
            })
            .await
            .unwrap();
    }

    async fn replies(&self) -> Vec<Form> {
        self.zulip
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|request| {
                url::form_urlencoded::parse(&request.body)
                    .into_owned()
                    .collect()
            })
            .collect()
    }

    async fn answers(&self) -> Vec<String> {
        self.replies()
            .await
            .into_iter()
            .map(|mut reply| reply.remove("content").unwrap())
            .collect()
    }
}

#[sqlx::test]
async fn a_phrase_in_a_channel_message_is_answered_in_the_same_topic(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO).await;
    chat.save("gg", 1, "Good game!").await;

    chat.say("chess", "games", "That was close. GG!").await;

    assert_eq!(
        chat.replies().await,
        [posted("chess", "games", "Good game!")]
    );
}

#[sqlx::test]
async fn a_message_without_any_phrase_as_whole_words_is_not_answered(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO).await;
    chat.save("gg", 1, "Good game!").await;

    chat.say("chess", "games", "I like eggs").await;

    assert_eq!(chat.replies().await, []);
}

#[sqlx::test]
async fn each_phrase_in_a_message_is_answered(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO).await;
    chat.save("gg", 1, "Good game!").await;
    chat.save("rules", 2, "Read the rules.").await;

    chat.say("chess", "games", "gg, and what are the rules")
        .await;

    let answers: BTreeSet<String> = chat.answers().await.into_iter().collect();
    assert_eq!(
        answers,
        BTreeSet::from(["Good game!".to_owned(), "Read the rules.".to_owned()])
    );
}

#[sqlx::test]
async fn a_phrase_with_several_responses_is_answered_with_any_of_them(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO).await;
    chat.save("gg", 1, "Good game!").await;
    chat.save("gg", 2, "Well played!").await;
    chat.save("rules", 3, "Read the rules.").await;

    for _ in 0..20 {
        chat.say("chess", "games", "gg").await;
    }

    let answers = chat.answers().await;
    let distinct: BTreeSet<&str> = answers.iter().map(String::as_str).collect();
    assert_eq!(answers.len(), 20);
    assert_eq!(distinct, BTreeSet::from(["Good game!", "Well played!"]));
}

#[sqlx::test]
async fn a_phrase_waits_out_its_cooldown_in_one_topic_but_not_in_others(pool: PgPool) {
    let chat = Chat::start(pool, Duration::from_hours(1)).await;
    chat.save("gg", 1, "Good game!").await;

    chat.say("chess", "games", "gg").await;
    chat.say("chess", "games", "gg again").await;
    chat.say("chess", "round 2", "gg").await;

    assert_eq!(
        chat.replies().await,
        [
            posted("chess", "games", "Good game!"),
            posted("chess", "round 2", "Good game!"),
        ]
    );
}

#[sqlx::test]
async fn an_exact_phrase_is_answered_only_in_its_own_case(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO).await;
    chat.save_exact("GG", 1, "GG WP!").await;

    chat.say("chess", "games", "gg").await;
    chat.say("chess", "games", "Gg").await;
    chat.say("chess", "games", "GG!").await;

    assert_eq!(chat.replies().await, [posted("chess", "games", "GG WP!")]);
}

#[sqlx::test]
async fn a_message_is_answered_once_from_every_response_its_case_matches(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO).await;
    chat.save("gg", 1, "Good game!").await;
    chat.save_exact("GG", 2, "GG WP!").await;

    for _ in 0..20 {
        chat.say("chess", "games", "GG").await;
    }
    for _ in 0..20 {
        chat.say("chess", "games", "gg").await;
    }

    let answers = chat.answers().await;
    assert_eq!(answers.len(), 40);
    let (shouted, quiet) = answers.split_at(20);
    let shouted: BTreeSet<&str> = shouted.iter().map(String::as_str).collect();
    let quiet: BTreeSet<&str> = quiet.iter().map(String::as_str).collect();
    assert_eq!(shouted, BTreeSet::from(["Good game!", "GG WP!"]));
    assert_eq!(quiet, BTreeSet::from(["Good game!"]));
}

#[sqlx::test]
async fn a_phrase_in_another_case_waits_out_the_same_cooldown(pool: PgPool) {
    let chat = Chat::start(pool, Duration::from_hours(1)).await;
    chat.save("gg", 1, "Good game!").await;
    chat.save_exact("GG", 2, "GG WP!").await;

    chat.say("chess", "games", "gg").await;
    chat.say("chess", "games", "GG").await;

    assert_eq!(
        chat.replies().await,
        [posted("chess", "games", "Good game!")]
    );
}
