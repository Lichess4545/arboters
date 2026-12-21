use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use kameo::actor::Spawn;
use secrecy::SecretString;
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::mpsc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::accounts::{
    Holding, LeagueName, LinkingStep, NamedLeague, PageLinks, PostgresAccounts, Row, Rule, Sharing,
    Slot, Unlinking,
};
use crate::chat::{ChatUserId, Email};
use crate::game_monitor::http_client;
use crate::testing::{
    Collected, Collector, chat_user, heltour_at, league, link, named_league, page_owner,
    public_url, rows, set_rule, shared_account, user_id,
};
use crate::zulip::{self, BotEmail, InboxConfig, ZulipMessenger};

const NEWCOMER: ChatUserId = ChatUserId(23);

fn newcomer() -> ChatUser {
    chat_user(NEWCOMER, "New Member")
}

fn open_leagues() -> Vec<NamedLeague> {
    vec![
        named_league("heltour", "team4545", "Team 4545"),
        named_league("heltour", "lonewolf", "Lone Wolf"),
    ]
}

type Form = BTreeMap<String, String>;

async fn heltour_answering(answer: ResponseTemplate) -> MockServer {
    heltour_finding(answer, alice_linked_to(200, "23")).await
}

async fn heltour_finding(found: ResponseTemplate, linked: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v2/players/by-email/"))
        .respond_with(found)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path("/api/v2/players/alice/chat-account/"))
        .respond_with(linked)
        .mount(&server)
        .await;
    server
}

fn alice_linked_to(status: u16, chat_user: &str) -> ResponseTemplate {
    ResponseTemplate::new(status)
        .set_body_json(json!({ "name": "Alice", "id": "alice", "chatUserId": chat_user }))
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

fn messenger_for(zulip: &MockServer) -> ZulipMessenger {
    let config = zulip::Config {
        site: zulip.uri().parse().unwrap(),
        email: BotEmail::try_new("bot@chess.zulipchat.example.com").unwrap(),
        api_key: SecretString::from("key"),
        inbox: InboxConfig::default(),
    };
    ZulipMessenger::new(http_client().unwrap(), &config)
}

struct Welcome {
    sent: Vec<Form>,
    reported: Vec<LinkingProgress>,
}

async fn join(pool: &PgPool, heltour: &MockServer, email: Option<&str>) -> Vec<Form> {
    join_while_open(pool, heltour, email, open_leagues)
        .await
        .sent
}

async fn join_reporting(pool: &PgPool, heltour: &MockServer, email: Option<&str>) -> Welcome {
    join_while_open(pool, heltour, email, open_leagues).await
}

fn newcomer_progress(step: LinkingStep) -> LinkingProgress {
    LinkingProgress {
        chat_user: NEWCOMER,
        step,
    }
}

async fn join_while_open(
    pool: &PgPool,
    heltour: &MockServer,
    email: Option<&str>,
    open: fn() -> Vec<NamedLeague>,
) -> Welcome {
    let zulip = zulip_accepting_messages().await;
    let accounts = PostgresAccounts::new(pool.clone());
    let links = PageLinks::new(accounts.clone(), public_url(), Duration::from_mins(15));
    let progress = Collected::start();
    let linker = Linker::new(
        Linking::new(accounts, heltour_at(heltour)),
        links,
        heltour_at(heltour),
        OpenLeagues::new(open),
        messenger_for(&zulip),
        progress.recipient(),
    );
    let (watches, mut watching) = mpsc::unbounded_channel();
    let inbox = Collector::spawn(Collector(watches));
    let linker = Linker::spawn((linker, inbox.recipient::<WatchJoins>()));
    watching.recv().await.unwrap();
    linker
        .ask(Joined {
            user: newcomer(),
            email: email.map(|email| Email::try_new(email).unwrap()),
        })
        .await
        .unwrap();
    Welcome {
        sent: sent_messages(&zulip).await,
        reported: progress.all().await,
    }
}

async fn sent_messages(zulip: &MockServer) -> Vec<Form> {
    zulip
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

async fn assert_asked_to_link(pool: &PgPool, sent: &[Form]) {
    let [welcome] = sent else {
        panic!("expected one welcome, sent {sent:?}");
    };
    assert_eq!((&*welcome["type"], &*welcome["to"]), ("direct", "[23]"));
    assert_eq!(
        page_owner(pool, &welcome["content"]).await,
        Some(newcomer())
    );
}

async fn heltour_refusing(status: u16) -> MockServer {
    heltour_answering(ResponseTemplate::new(status).set_body_json(json!({ "detail": "refused" })))
        .await
}

fn alice_found() -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(json!({ "name": "Alice", "id": "alice" }))
}

#[sqlx::test]
async fn a_user_who_joins_with_a_players_email_shares_that_players_account_and_is_sent_nothing(
    pool: PgPool,
) {
    let heltour = heltour_answering(alice_found()).await;

    let welcome = join_reporting(&pool, &heltour, Some("alice@example.com")).await;

    assert_eq!(
        shared_account(&pool, NEWCOMER).await,
        Some(user_id("alice"))
    );
    assert_eq!(welcome.sent, Vec::<Form>::new());
    assert_eq!(
        welcome.reported,
        vec![newcomer_progress(LinkingStep::LinkedOnJoining)]
    );
}

#[sqlx::test]
async fn a_player_who_joins_while_no_league_is_open_shares_their_account_for_the_leagues_to_come(
    pool: PgPool,
) {
    let heltour = heltour_answering(alice_found()).await;

    join_while_open(&pool, &heltour, Some("alice@example.com"), Vec::new).await;

    assert_eq!(
        shared_account(&pool, NEWCOMER).await,
        Some(user_id("alice"))
    );
}

#[sqlx::test]
async fn a_player_who_joins_already_sharing_another_account_keeps_it_and_no_separate_league_is_filled(
    pool: PgPool,
) {
    let heltour = heltour_answering(alice_found()).await;
    set_rule(
        &pool,
        &league("heltour", "lonewolf"),
        Rule::Accounts(Sharing::Separate),
    )
    .await;
    link(&pool, NEWCOMER, &Slot::Shared, "alice_alt", &[]).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_eq!(
        rows(&pool, NEWCOMER, &open_leagues()).await,
        vec![
            Row::Shared {
                leagues: vec![LeagueName::try_new("Team 4545").unwrap()],
                holding: Holding::Linked {
                    account: user_id("alice_alt"),
                    unlinking: Unlinking::Forbidden,
                },
            },
            Row::Separate {
                league: named_league("heltour", "lonewolf", "Lone Wolf"),
                holding: Holding::Empty {
                    usable: BTreeSet::from([user_id("alice_alt")]),
                },
            },
        ]
    );
    assert_eq!(sent, Vec::<Form>::new());
}

#[sqlx::test]
async fn a_user_who_joins_with_an_email_no_player_has_is_sent_a_link_to_link_their_account(
    pool: PgPool,
) {
    let heltour = heltour_refusing(404).await;

    let sent = join(&pool, &heltour, Some("nobody@example.com")).await;

    assert_asked_to_link(&pool, &sent).await;
}

#[sqlx::test]
async fn a_user_who_joins_with_an_email_several_players_have_is_sent_a_link_to_link_their_account(
    pool: PgPool,
) {
    let heltour = heltour_refusing(409).await;

    let sent = join(&pool, &heltour, Some("shared@example.com")).await;

    assert_asked_to_link(&pool, &sent).await;
}

#[sqlx::test]
async fn a_user_who_joins_without_a_real_email_is_sent_a_link_to_link_their_account(pool: PgPool) {
    let heltour = heltour_refusing(404).await;

    let welcome = join_reporting(&pool, &heltour, None).await;

    assert_asked_to_link(&pool, &welcome.sent).await;
    assert_eq!(
        welcome.reported,
        vec![newcomer_progress(LinkingStep::SentLinkOnJoining)]
    );
}

#[sqlx::test]
async fn a_user_whose_email_heltour_rejects_is_sent_a_link_to_link_their_account(pool: PgPool) {
    let heltour = heltour_refusing(400).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_asked_to_link(&pool, &sent).await;
}

#[sqlx::test]
async fn a_user_who_joins_while_heltour_refuses_the_token_is_sent_a_link_to_link_their_account(
    pool: PgPool,
) {
    let heltour = heltour_refusing(403).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_asked_to_link(&pool, &sent).await;
}

#[sqlx::test]
async fn a_player_whose_account_the_league_site_cannot_link_is_sent_a_link_to_link_their_account(
    pool: PgPool,
) {
    let heltour = heltour_finding(alice_found(), ResponseTemplate::new(500)).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_asked_to_link(&pool, &sent).await;
    assert_eq!(shared_account(&pool, NEWCOMER).await, None);
}

#[sqlx::test]
async fn a_player_whose_account_someone_else_has_linked_is_sent_a_link_to_link_their_account(
    pool: PgPool,
) {
    let heltour = heltour_answering(alice_found()).await;
    link(&pool, ChatUserId(24), &Slot::Shared, "alice", &[]).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_asked_to_link(&pool, &sent).await;
    assert_eq!(shared_account(&pool, NEWCOMER).await, None);
}

#[sqlx::test]
async fn a_player_whose_account_the_league_site_links_to_someone_else_is_told_so_with_a_link(
    pool: PgPool,
) {
    let heltour = heltour_finding(alice_found(), alice_linked_to(409, "24")).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_asked_to_link(&pool, &sent).await;
    assert!(
        sent[0]["content"]
            .contains("The league site links `alice` to someone else. Contact a moderator."),
        "{sent:?}"
    );
    assert_eq!(shared_account(&pool, NEWCOMER).await, None);
}

#[sqlx::test]
async fn a_player_whose_account_the_league_site_has_for_an_old_slack_account_is_told_so_with_a_link(
    pool: PgPool,
) {
    let heltour = heltour_finding(alice_found(), alice_linked_to(409, "U024BE7LH")).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_asked_to_link(&pool, &sent).await;
    assert!(
        sent[0]["content"].contains(
            "The league site still has an old Slack account for `alice`. Contact a moderator to update it."
        ),
        "{sent:?}"
    );
    assert_eq!(shared_account(&pool, NEWCOMER).await, None);
}
