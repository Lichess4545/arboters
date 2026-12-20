use std::collections::BTreeMap;
use std::time::Duration;

use kameo::actor::Spawn;
use secrecy::SecretString;
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::mpsc;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::accounts::{NamedLeague, PageLinks, PostgresAccounts, Rule, Sharing};
use crate::chat::Email;
use crate::game_monitor::http_client;
use crate::heltour::{self, Heltour};
use crate::testing::{
    Collector, chat_user, league, linked_accounts, named_league, page_owner, public_url, set_rule,
    user_id,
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
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v2/players/by-email/"))
        .respond_with(answer)
        .mount(&server)
        .await;
    server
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

fn heltour_at(server: &MockServer) -> Heltour {
    let config = heltour::Config {
        base_url: Url::parse(&format!("{}/api/", server.uri())).unwrap(),
        token: SecretString::from("heltour_secret"),
    };
    Heltour::new(http_client().unwrap(), &config)
}

async fn join(pool: &PgPool, heltour: &MockServer, email: Option<&str>) -> Vec<Form> {
    join_while_open(pool, heltour, email, open_leagues).await
}

async fn join_while_open(
    pool: &PgPool,
    heltour: &MockServer,
    email: Option<&str>,
    open: fn() -> Vec<NamedLeague>,
) -> Vec<Form> {
    let zulip = zulip_accepting_messages().await;
    let accounts = PostgresAccounts::new(pool.clone());
    let links = PageLinks::new(accounts.clone(), public_url(), Duration::from_mins(15));
    let linker = Linker::new(
        accounts,
        links,
        heltour_at(heltour),
        OpenLeagues::new(open),
        messenger_for(&zulip),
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
    sent_messages(&zulip).await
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

#[sqlx::test]
async fn a_user_who_joins_with_a_players_email_is_linked_in_each_open_league_not_yet_linked(
    pool: PgPool,
) {
    let heltour = heltour_answering(
        ResponseTemplate::new(200).set_body_json(json!({ "name": "Alice", "id": "alice" })),
    )
    .await;
    let lonewolf = named_league("heltour", "lonewolf", "Lone Wolf");
    set_rule(&pool, &lonewolf.league, Rule::Accounts(Sharing::Separate)).await;
    PostgresAccounts::new(pool.clone())
        .fill(NEWCOMER, &[lonewolf], &user_id("alice_alt"))
        .await
        .unwrap();

    join(&pool, &heltour, Some("alice@example.com")).await;

    assert_eq!(
        linked_accounts(&pool, NEWCOMER).await,
        BTreeMap::from([
            (league("heltour", "team4545"), user_id("alice")),
            (league("heltour", "lonewolf"), user_id("alice_alt")),
        ])
    );
}

#[sqlx::test]
async fn a_player_who_joins_while_no_league_is_open_is_sent_a_link_to_link_their_account(
    pool: PgPool,
) {
    let heltour = heltour_answering(
        ResponseTemplate::new(200).set_body_json(json!({ "name": "Alice", "id": "alice" })),
    )
    .await;

    let sent = join_while_open(&pool, &heltour, Some("alice@example.com"), Vec::new).await;

    assert_asked_to_link(&pool, &sent).await;
}

#[sqlx::test]
async fn a_player_who_joins_already_linked_while_no_league_is_open_is_sent_nothing(pool: PgPool) {
    let heltour = heltour_answering(
        ResponseTemplate::new(200).set_body_json(json!({ "name": "Alice", "id": "alice" })),
    )
    .await;
    PostgresAccounts::new(pool.clone())
        .fill(
            NEWCOMER,
            &[named_league("heltour", "lonewolf", "Lone Wolf")],
            &user_id("alice"),
        )
        .await
        .unwrap();

    let sent = join_while_open(&pool, &heltour, Some("alice@example.com"), Vec::new).await;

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

    let sent = join(&pool, &heltour, None).await;

    assert_asked_to_link(&pool, &sent).await;
}

#[sqlx::test]
async fn a_user_whose_email_heltour_rejects_is_sent_nothing(pool: PgPool) {
    let heltour = heltour_refusing(400).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_eq!(sent, Vec::<Form>::new());
}

#[sqlx::test]
async fn a_user_who_joins_while_heltour_refuses_the_token_is_sent_nothing(pool: PgPool) {
    let heltour = heltour_refusing(403).await;

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_eq!(sent, Vec::<Form>::new());
}

#[sqlx::test]
async fn a_player_who_already_shares_another_account_is_linked_only_in_the_separate_leagues(
    pool: PgPool,
) {
    let heltour = heltour_answering(
        ResponseTemplate::new(200).set_body_json(json!({ "name": "Alice", "id": "alice" })),
    )
    .await;
    set_rule(
        &pool,
        &league("heltour", "lonewolf"),
        Rule::Accounts(Sharing::Separate),
    )
    .await;
    PostgresAccounts::new(pool.clone())
        .fill(
            NEWCOMER,
            &[named_league("spreadsheet", "summer", "Summer Swiss")],
            &user_id("alice_alt"),
        )
        .await
        .unwrap();

    let sent = join(&pool, &heltour, Some("alice@example.com")).await;

    assert_eq!(
        linked_accounts(&pool, NEWCOMER).await,
        BTreeMap::from([
            (league("spreadsheet", "summer"), user_id("alice_alt")),
            (league("heltour", "lonewolf"), user_id("alice")),
        ])
    );
    assert_eq!(sent, Vec::<Form>::new());
}
