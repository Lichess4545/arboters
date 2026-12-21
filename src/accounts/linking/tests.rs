use serde_json::json;
use sqlx::PgPool;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::accounts::{PostgresAccounts, Rule, Sharing, Unlinking};
use crate::heltour::Heltour;
use crate::testing::{
    LeagueSite, heltour_at, link, named_league, set_rule, shared_account, user_id,
};

const ALICE: ChatUserId = ChatUserId(23);
const BOB: ChatUserId = ChatUserId(24);

fn blindfold() -> NamedLeague {
    named_league("heltour", "blindfold", "Blindfold")
}

fn open() -> Vec<NamedLeague> {
    vec![
        named_league("heltour", "team4545", "Team 4545"),
        blindfold(),
    ]
}

fn blind() -> Slot {
    Slot::Separate(blindfold().league)
}

async fn separate_blindfold(pool: &PgPool) {
    set_rule(pool, &blindfold().league, Rule::Accounts(Sharing::Separate)).await;
}

async fn allow_unlinking_everywhere(pool: &PgPool) {
    for league in open() {
        set_rule(pool, &league.league, Rule::Unlinking(Unlinking::Allowed)).await;
    }
}

fn linking<C: ChatAccounts>(pool: &PgPool, chat_accounts: C) -> Linking<PostgresAccounts, C> {
    Linking::new(PostgresAccounts::new(pool.clone()), chat_accounts)
}

async fn sign_in<C: ChatAccounts>(
    linking: &Linking<PostgresAccounts, C>,
    slot: &Slot,
    account: &str,
) -> LinkOutcome {
    linking
        .link(ALICE, slot, &Choice::SignedInAs(user_id(account)), &open())
        .await
        .unwrap()
}

async fn sign_in_as_alice<C: ChatAccounts>(pool: &PgPool, chat_accounts: C) -> LinkOutcome {
    sign_in(&linking(pool, chat_accounts), &Slot::Shared, "alice").await
}

fn chat_account_of(account: &str) -> String {
    format!("/api/v2/players/{account}/chat-account/")
}

fn holding(account: &str, holder: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .set_body_json(json!({ "name": account, "id": account, "chatUserId": holder }))
}

async fn heltour_holding(players: &[(&str, Option<&str>, &str)]) -> (MockServer, Heltour) {
    let server = MockServer::start().await;
    for (account, holder, claimer) in players {
        let held = holder.map_or_else(
            || ResponseTemplate::new(404),
            |holder| holding(account, holder),
        );
        Mock::given(method("GET"))
            .and(path(chat_account_of(account)))
            .respond_with(held)
            .mount(&server)
            .await;
        Mock::given(method("PUT"))
            .and(path(chat_account_of(account)))
            .respond_with(holding(account, claimer))
            .mount(&server)
            .await;
        Mock::given(method("DELETE"))
            .and(path(chat_account_of(account)))
            .respond_with(ResponseTemplate::new(204))
            .mount(&server)
            .await;
    }
    let heltour = heltour_at(&server);
    (server, heltour)
}

fn players(accounts: &[&str]) -> ResponseTemplate {
    let players: Vec<_> = accounts
        .iter()
        .map(|account| json!({ "name": account, "id": account }))
        .collect();
    ResponseTemplate::new(200).set_body_json(json!({ "players": players }))
}

async fn heltour_linking_to_alice(server: &MockServer, accounts: &[&str]) {
    Mock::given(method("GET"))
        .and(path("/api/v2/players/by-chat-user/23/"))
        .respond_with(players(accounts))
        .mount(server)
        .await;
}

async fn heltour_linking_alice_to(holder: Option<&str>) -> (MockServer, Heltour) {
    heltour_holding(&[("alice", holder, "23")]).await
}

async fn asked(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| {
            let account = request.url.path_segments().unwrap().nth(3).unwrap();
            format!("{} {account}", request.method)
        })
        .collect()
}

#[sqlx::test]
async fn a_link_refused_here_is_refused_before_the_league_site_is_asked(pool: PgPool) {
    let not_offered = linking(&pool, LeagueSite::Unreachable)
        .link(
            ALICE,
            &Slot::Shared,
            &Choice::Use(user_id("alice")),
            &open(),
        )
        .await
        .unwrap();

    assert_eq!(not_offered, LinkOutcome::NotOffered);
}

#[sqlx::test]
async fn an_account_the_league_site_links_to_someone_else_is_linked_nowhere(pool: PgPool) {
    let outcome = sign_in_as_alice(&pool, LeagueSite::LinkedToAnother).await;

    assert_eq!(
        outcome,
        LinkOutcome::OwnedByAnotherOnLeagueSite(user_id("alice"))
    );
    assert_eq!(shared_account(&pool, ALICE).await, None);
}

#[sqlx::test]
async fn nothing_is_linked_while_the_league_site_cannot_be_reached(pool: PgPool) {
    let outcome = sign_in_as_alice(&pool, LeagueSite::Unreachable).await;

    assert_eq!(outcome, LinkOutcome::LeagueSiteUnavailable);
    assert_eq!(shared_account(&pool, ALICE).await, None);
}

#[sqlx::test]
async fn an_account_the_league_site_already_links_to_its_user_is_linked(pool: PgPool) {
    let outcome = sign_in_as_alice(&pool, LeagueSite::Linked).await;

    assert_eq!(outcome, LinkOutcome::Linked(Link::Shared(user_id("alice"))));
}

#[sqlx::test]
async fn an_account_free_on_the_league_site_is_claimed_there_then_linked_here(pool: PgPool) {
    let (server, heltour) = heltour_linking_alice_to(None).await;

    let outcome = sign_in_as_alice(&pool, heltour).await;

    assert_eq!(outcome, LinkOutcome::Linked(Link::Shared(user_id("alice"))));
    assert_eq!(asked(&server).await, ["GET alice", "PUT alice"]);
}

#[sqlx::test]
async fn a_claim_made_for_a_link_refused_when_recorded_is_released(pool: PgPool) {
    let (server, heltour) = heltour_linking_alice_to(None).await;
    link(&pool, BOB, &Slot::Shared, "alice", &open()).await;

    let outcome = sign_in_as_alice(&pool, heltour).await;

    assert_eq!(outcome, LinkOutcome::OwnedByAnother);
    assert_eq!(
        asked(&server).await,
        ["GET alice", "PUT alice", "DELETE alice"]
    );
}

#[sqlx::test]
async fn a_claim_that_was_already_theirs_is_kept_when_the_link_is_refused(pool: PgPool) {
    let (server, heltour) = heltour_linking_alice_to(Some("23")).await;
    link(&pool, BOB, &Slot::Shared, "alice", &open()).await;

    let outcome = sign_in_as_alice(&pool, heltour).await;

    assert_eq!(outcome, LinkOutcome::OwnedByAnother);
    assert_eq!(asked(&server).await, ["GET alice"]);
}

#[sqlx::test]
async fn unlinking_the_shared_account_releases_it_on_the_league_site_even_while_a_separate_league_uses_it(
    pool: PgPool,
) {
    let (server, heltour) = heltour_linking_alice_to(Some("23")).await;
    separate_blindfold(&pool).await;
    allow_unlinking_everywhere(&pool).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
    link(&pool, ALICE, &blind(), "alice", &open()).await;

    linking(&pool, heltour)
        .unlink(ALICE, &Slot::Shared, &open())
        .await
        .unwrap();

    assert_eq!(asked(&server).await, ["DELETE alice"]);
}

#[sqlx::test]
async fn changing_the_shared_account_releases_the_old_one_and_claims_the_new_one_on_the_league_site(
    pool: PgPool,
) {
    let (server, heltour) = heltour_holding(&[("alice", None, "23"), ("alice2", None, "23")]).await;
    allow_unlinking_everywhere(&pool).await;
    let linking = linking(&pool, heltour);
    sign_in(&linking, &Slot::Shared, "alice").await;

    linking.unlink(ALICE, &Slot::Shared, &open()).await.unwrap();
    sign_in(&linking, &Slot::Shared, "alice2").await;

    assert_eq!(
        asked(&server).await,
        [
            "GET alice",
            "PUT alice",
            "DELETE alice",
            "GET alice2",
            "PUT alice2"
        ]
    );
}

#[sqlx::test]
async fn a_separate_leagues_account_is_linked_and_unlinked_without_asking_the_league_site(
    pool: PgPool,
) {
    for account in ["alice_blind", "alice"] {
        let (server, heltour) = heltour_holding(&[(account, None, "23")]).await;
        separate_blindfold(&pool).await;
        allow_unlinking_everywhere(&pool).await;
        link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
        let linking = linking(&pool, heltour);

        let linked = sign_in(&linking, &blind(), account).await;
        let unlinked = linking.unlink(ALICE, &blind(), &open()).await.unwrap();

        assert_eq!(
            (linked, unlinked),
            (
                LinkOutcome::Linked(Link::Separate(blindfold(), user_id(account))),
                UnlinkOutcome::Unlinked(Link::Separate(blindfold(), user_id(account)))
            ),
            "{account}"
        );
        assert_eq!(asked(&server).await, Vec::<String>::new(), "{account}");
    }
}

#[sqlx::test]
async fn an_account_unlinks_while_the_league_site_cannot_be_reached(pool: PgPool) {
    allow_unlinking_everywhere(&pool).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;

    let outcome = linking(&pool, LeagueSite::Unreachable)
        .unlink(ALICE, &Slot::Shared, &open())
        .await
        .unwrap();

    assert_eq!(
        outcome,
        UnlinkOutcome::Unlinked(Link::Shared(user_id("alice")))
    );
    assert_eq!(shared_account(&pool, ALICE).await, None);
}

#[sqlx::test]
async fn an_account_the_league_site_has_for_an_old_slack_account_is_linked_nowhere(pool: PgPool) {
    let outcome = sign_in_as_alice(&pool, LeagueSite::OldSlackAccount).await;

    assert_eq!(
        outcome,
        LinkOutcome::OldSlackAccountOnLeagueSite(user_id("alice"))
    );
    assert_eq!(shared_account(&pool, ALICE).await, None);
}

#[sqlx::test]
async fn a_page_tells_the_league_site_status_of_the_shared_account(pool: PgPool) {
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;

    for (league_site, status) in [
        (LeagueSite::Empty, LeagueSiteStatus::Linked),
        (LeagueSite::Linked, LeagueSiteStatus::Linked),
        (LeagueSite::LinkedToAnother, LeagueSiteStatus::HeldByAnother),
        (
            LeagueSite::OldSlackAccount,
            LeagueSiteStatus::OldSlackAccount,
        ),
        (LeagueSite::Unreachable, LeagueSiteStatus::Unchecked),
    ] {
        let page = linking(&pool, league_site)
            .page(ALICE, &open())
            .await
            .unwrap();

        assert_eq!(page.league_site, Some(status), "{league_site:?}");
    }
}

#[sqlx::test]
async fn a_page_without_a_shared_account_asks_the_league_site_nothing(pool: PgPool) {
    let (server, heltour) = heltour_holding(&[("alice_blind", None, "23")]).await;
    heltour_linking_to_alice(&server, &["alice_blind"]).await;
    separate_blindfold(&pool).await;
    link(&pool, ALICE, &blind(), "alice_blind", &open()).await;

    let page = linking(&pool, heltour).page(ALICE, &open()).await.unwrap();

    assert_eq!(page.league_site, None);
    assert_eq!(asked(&server).await, Vec::<String>::new());
}

#[sqlx::test]
async fn filling_the_league_site_claims_each_empty_shared_account_for_its_owner_and_moves_on(
    pool: PgPool,
) {
    let (server, heltour) = heltour_holding(&[
        ("alice", None, "23"),
        ("bob", Some("U024BE7LH"), "U024BE7LH"),
        ("carol", None, "25"),
    ])
    .await;
    Mock::given(method("GET"))
        .and(path(chat_account_of("alice")))
        .respond_with(ResponseTemplate::new(500))
        .with_priority(1)
        .mount(&server)
        .await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
    link(&pool, BOB, &Slot::Shared, "bob", &open()).await;
    link(&pool, ChatUserId(25), &Slot::Shared, "carol", &open()).await;

    linking(&pool, heltour).fill_league_site().await;

    assert_eq!(
        asked(&server).await,
        ["GET alice", "GET bob", "GET carol", "PUT carol"]
    );
}

#[sqlx::test]
async fn filling_the_league_site_never_sends_a_separate_leagues_account(pool: PgPool) {
    let (server, heltour) = heltour_holding(&[
        ("alice", Some("23"), "23"),
        ("alice_blind", None, "23"),
        ("bob_blind", None, "24"),
    ])
    .await;
    heltour_linking_to_alice(&server, &["alice"]).await;
    alice_with_a_blindfold_account(&pool).await;
    link(&pool, BOB, &blind(), "bob_blind", &open()).await;

    linking(&pool, heltour).fill_league_site().await;

    assert_eq!(asked(&server).await, ["GET by-chat-user", "GET alice"]);
}

async fn alice_with_a_blindfold_account(pool: &PgPool) {
    separate_blindfold(pool).await;
    link(pool, ALICE, &Slot::Shared, "alice", &open()).await;
    link(pool, ALICE, &blind(), "alice_blind", &open()).await;
}

async fn heltour_answering_first(server: &MockServer, at: &str, answer: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(at))
        .respond_with(answer)
        .up_to_n_times(1)
        .with_priority(1)
        .mount(server)
        .await;
}

#[sqlx::test]
async fn the_league_site_is_repaired_once_by_releasing_only_their_separate_leagues_accounts_and_relinking_the_shared_one(
    pool: PgPool,
) {
    let (server, heltour) = heltour_holding(&[
        ("alice", Some("23"), "23"),
        ("alice_blind", Some("23"), "23"),
    ])
    .await;
    heltour_linking_to_alice(&server, &["alice"]).await;
    heltour_answering_first(
        &server,
        "/api/v2/players/by-chat-user/23/",
        players(&["alice", "alice_blind", "alice_old"]),
    )
    .await;
    heltour_answering_first(
        &server,
        &chat_account_of("alice"),
        ResponseTemplate::new(404),
    )
    .await;
    alice_with_a_blindfold_account(&pool).await;
    let linking = linking(&pool, heltour);

    linking.page(ALICE, &open()).await.unwrap();
    let repaired = asked(&server).await;
    linking.fill_league_site().await;

    assert_eq!(
        repaired,
        [
            "GET by-chat-user",
            "DELETE alice_blind",
            "DELETE alice",
            "GET alice",
            "PUT alice"
        ]
    );
    assert_eq!(
        asked(&server).await[repaired.len()..],
        ["GET by-chat-user", "GET alice"]
    );
}
