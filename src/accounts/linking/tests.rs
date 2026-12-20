use serde_json::json;
use sqlx::PgPool;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::accounts::{NewLink, PostgresAccounts, Rule, Sharing, Unlinking};
use crate::heltour::Heltour;
use crate::testing::{
    LeagueSite, heltour_at, link, named_league, set_rule, shared_account, user_id,
};

const ALICE: ChatUserId = ChatUserId(23);
const BOB: ChatUserId = ChatUserId(24);
const ALICES_CHAT_ACCOUNT: &str = "/api/v2/players/alice/chat-account/";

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

async fn allow_unlinking_everywhere(pool: &PgPool) {
    for league in open() {
        set_rule(pool, &league.league, Rule::Unlinking(Unlinking::Allowed)).await;
    }
}

fn linking<C: ChatAccounts>(pool: &PgPool, chat_accounts: C) -> Linking<PostgresAccounts, C> {
    Linking::new(PostgresAccounts::new(pool.clone()), chat_accounts)
}

async fn sign_in_as_alice<C: ChatAccounts>(pool: &PgPool, chat_accounts: C) -> LinkOutcome {
    linking(pool, chat_accounts)
        .link(
            ALICE,
            &Slot::Shared,
            &Choice::SignedInAs(user_id("alice")),
            &open(),
        )
        .await
        .unwrap()
}

async fn heltour_linking_alice_to(holder: Option<&str>) -> (MockServer, Heltour) {
    let server = MockServer::start().await;
    let held = holder.map_or_else(
        || ResponseTemplate::new(404),
        |holder| {
            ResponseTemplate::new(200)
                .set_body_json(json!({ "name": "Alice", "id": "alice", "chatUserId": holder }))
        },
    );
    Mock::given(method("GET"))
        .and(path(ALICES_CHAT_ACCOUNT))
        .respond_with(held)
        .mount(&server)
        .await;
    Mock::given(method("PUT"))
        .and(path(ALICES_CHAT_ACCOUNT))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({ "name": "Alice", "id": "alice", "chatUserId": "23" })),
        )
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path(ALICES_CHAT_ACCOUNT))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    let heltour = heltour_at(&server);
    (server, heltour)
}

async fn asked(server: &MockServer) -> Vec<String> {
    server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|request| request.method.to_string())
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
    let outcome = sign_in_as_alice(&pool, LeagueSite::HeldBy(BOB)).await;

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
    let outcome = sign_in_as_alice(&pool, LeagueSite::HeldBy(ALICE)).await;

    assert_eq!(
        outcome,
        LinkOutcome::Linked(NewLink::Shared(user_id("alice")))
    );
}

#[sqlx::test]
async fn an_account_free_on_the_league_site_is_claimed_there_then_linked_here(pool: PgPool) {
    let (server, heltour) = heltour_linking_alice_to(None).await;

    let outcome = sign_in_as_alice(&pool, heltour).await;

    assert_eq!(
        outcome,
        LinkOutcome::Linked(NewLink::Shared(user_id("alice")))
    );
    assert_eq!(asked(&server).await, ["GET", "PUT"]);
}

#[sqlx::test]
async fn a_claim_made_for_a_link_refused_when_recorded_is_released(pool: PgPool) {
    let (server, heltour) = heltour_linking_alice_to(None).await;
    link(&pool, BOB, &Slot::Shared, "alice", &open()).await;

    let outcome = sign_in_as_alice(&pool, heltour).await;

    assert_eq!(outcome, LinkOutcome::OwnedByAnother);
    assert_eq!(asked(&server).await, ["GET", "PUT", "DELETE"]);
}

#[sqlx::test]
async fn a_claim_that_was_already_theirs_is_kept_when_the_link_is_refused(pool: PgPool) {
    let (server, heltour) = heltour_linking_alice_to(Some("23")).await;
    link(&pool, BOB, &Slot::Shared, "alice", &open()).await;

    let outcome = sign_in_as_alice(&pool, heltour).await;

    assert_eq!(outcome, LinkOutcome::OwnedByAnother);
    assert_eq!(asked(&server).await, ["GET"]);
}

#[sqlx::test]
async fn unlinking_releases_on_the_league_site_only_an_account_its_user_links_nowhere_else(
    pool: PgPool,
) {
    let (server, heltour) = heltour_linking_alice_to(None).await;
    let linking = linking(&pool, heltour);
    set_rule(
        &pool,
        &blindfold().league,
        Rule::Accounts(Sharing::Separate),
    )
    .await;
    allow_unlinking_everywhere(&pool).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
    link(&pool, ALICE, &blind(), "alice", &open()).await;

    linking.unlink(ALICE, &blind(), &open()).await.unwrap();
    let still_linked = asked(&server).await;
    linking.unlink(ALICE, &Slot::Shared, &open()).await.unwrap();

    assert_eq!(still_linked, Vec::<String>::new());
    assert_eq!(asked(&server).await, ["DELETE"]);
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
        UnlinkOutcome::Unlinked {
            freed: Some(user_id("alice"))
        }
    );
    assert_eq!(shared_account(&pool, ALICE).await, None);
}

#[sqlx::test]
async fn a_page_names_each_linked_account_the_league_site_links_to_someone_else(pool: PgPool) {
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;

    for (league_site, held) in [
        (LeagueSite::HeldBy(BOB), vec![user_id("alice")]),
        (LeagueSite::HeldBy(ALICE), Vec::new()),
        (LeagueSite::Empty, Vec::new()),
        (LeagueSite::Unreachable, Vec::new()),
    ] {
        let page = linking(&pool, league_site)
            .page(ALICE, &open())
            .await
            .unwrap();

        assert_eq!(
            page.held_by_others,
            held.into_iter().collect(),
            "{league_site:?}"
        );
    }
}
