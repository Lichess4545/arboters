use kameo::actor::Spawn;
use secrecy::SecretString;
use serde_json::json;
use sqlx::PgPool;
use wiremock::matchers::path_regex;
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::accounts::LinkingStep;
use crate::game_monitor::http_client;
use crate::signups::PostgresSignUps;
use crate::testing::Collected;
use crate::zulip::{self, BotEmail, InboxConfig, ZulipMessenger};

const NEWCOMER: ChatUserId = ChatUserId(23);
const ANNOUNCEMENT: MessageId = MessageId(4545);
const REACTIONS: &str = "/api/v1/messages/4545/reactions";

struct Organization {
    zulip: MockServer,
    reactor: ActorRef<Reactor<PostgresSignUps, ZulipMessenger>>,
}

impl Organization {
    async fn start(pool: &PgPool) -> Self {
        let zulip = MockServer::start().await;
        Mock::given(path_regex(r"^/api/v1/messages/\d+/reactions$"))
            .respond_with(
                ResponseTemplate::new(200).set_body_json(json!({ "result": "success", "msg": "" })),
            )
            .mount(&zulip)
            .await;
        let config = zulip::Config {
            site: zulip.uri().parse().unwrap(),
            email: BotEmail::try_new("bot@chess.zulipchat.example.com").unwrap(),
            api_key: SecretString::from("key"),
            inbox: InboxConfig::default(),
        };
        let reactor = Reactor::spawn((
            Reactor::new(
                PostgresSignUps::new(pool.clone()),
                ZulipMessenger::new(http_client().unwrap(), &config),
            ),
            Collected::start().recipient(),
        ));
        Self { zulip, reactor }
    }

    async fn announce(&self, user: ChatUserId) {
        self.reactor
            .ask(JoinAnnounced {
                user,
                announcement: ANNOUNCEMENT,
            })
            .await
            .unwrap();
    }

    async fn report(&self, chat_user: ChatUserId, step: LinkingStep) {
        self.reactor
            .ask(LinkingProgress { chat_user, step })
            .await
            .unwrap();
    }

    async fn reactions(&self) -> Vec<(String, String)> {
        self.zulip
            .received_requests()
            .await
            .unwrap()
            .iter()
            .map(|request| {
                assert_eq!(request.url.path(), REACTIONS);
                let emoji = url::form_urlencoded::parse(&request.body)
                    .find(|(field, _)| field == "emoji_name")
                    .map(|(_, name)| name.into_owned())
                    .unwrap();
                (request.method.to_string(), emoji)
            })
            .collect()
    }
}

fn added(emoji: &[&str]) -> Vec<(String, String)> {
    emoji
        .iter()
        .map(|emoji| ("POST".to_owned(), (*emoji).to_owned()))
        .collect()
}

#[sqlx::test]
async fn a_user_linked_on_joining_gets_a_check_and_a_robot_once_announced(pool: PgPool) {
    let organization = Organization::start(&pool).await;

    organization
        .report(NEWCOMER, LinkingStep::LinkedOnJoining)
        .await;
    assert_eq!(organization.reactions().await, added(&[]));
    organization.announce(NEWCOMER).await;

    assert_eq!(organization.reactions().await, added(&["check", "robot"]));
}

#[sqlx::test]
async fn an_announced_user_gets_a_check_and_a_robot_once_linked_on_joining(pool: PgPool) {
    let organization = Organization::start(&pool).await;

    organization.announce(NEWCOMER).await;
    assert_eq!(organization.reactions().await, added(&[]));
    organization
        .report(NEWCOMER, LinkingStep::LinkedOnJoining)
        .await;

    assert_eq!(organization.reactions().await, added(&["check", "robot"]));
}

#[sqlx::test]
async fn a_user_sent_the_link_on_joining_gets_an_hourglass_once_announced(pool: PgPool) {
    let organization = Organization::start(&pool).await;

    organization
        .report(NEWCOMER, LinkingStep::SentLinkOnJoining)
        .await;
    organization.announce(NEWCOMER).await;

    assert_eq!(organization.reactions().await, added(&["time_ticking"]));
}

#[sqlx::test]
async fn a_user_who_links_through_the_link_loses_the_hourglass_and_gets_a_check_and_a_raised_hand(
    pool: PgPool,
) {
    let organization = Organization::start(&pool).await;
    organization.announce(NEWCOMER).await;
    organization
        .report(NEWCOMER, LinkingStep::SentLinkOnJoining)
        .await;

    organization
        .report(NEWCOMER, LinkingStep::LinkedSharedAccount)
        .await;

    assert_eq!(
        organization.reactions().await,
        vec![
            ("POST".to_owned(), "time_ticking".to_owned()),
            ("DELETE".to_owned(), "time_ticking".to_owned()),
            ("POST".to_owned(), "check".to_owned()),
            ("POST".to_owned(), "raising_hand".to_owned()),
        ]
    );
}

#[sqlx::test]
async fn a_shared_link_shows_nothing_for_a_user_who_was_not_waiting_on_the_link(pool: PgPool) {
    let organization = Organization::start(&pool).await;
    organization.announce(NEWCOMER).await;
    organization
        .report(NEWCOMER, LinkingStep::LinkedOnJoining)
        .await;

    organization
        .report(NEWCOMER, LinkingStep::LinkedSharedAccount)
        .await;
    organization
        .report(ChatUserId(24), LinkingStep::LinkedSharedAccount)
        .await;
    organization.announce(ChatUserId(24)).await;

    assert_eq!(organization.reactions().await, added(&["check", "robot"]));
}
