use sqlx::PgPool;

use super::*;
use crate::testing::{chat_user, league, linked_accounts, named_league, set_rule, user_id};

const ALICE: ChatUserId = ChatUserId(23);
const BOB: ChatUserId = ChatUserId(24);

fn alice() -> ChatUser {
    chat_user(ALICE, "Alice")
}

const SEPARATE: Rule = Rule::Accounts(Sharing::Separate);
const SHARED: Rule = Rule::Accounts(Sharing::Shared);

fn team4545() -> NamedLeague {
    named_league("heltour", "team4545", "Team 4545")
}

fn lonewolf() -> NamedLeague {
    named_league("heltour", "lonewolf", "Lone Wolf")
}

fn blindfold() -> NamedLeague {
    named_league("heltour", "blindfold", "Blindfold")
}

async fn fill(pool: &PgPool, league: NamedLeague, account: &str) -> u64 {
    PostgresAccounts::new(pool.clone())
        .fill(ALICE, &[league], &user_id(account))
        .await
        .unwrap()
}

#[sqlx::test]
async fn filling_links_the_account_to_each_empty_slot_and_leaves_the_filled_ones(pool: PgPool) {
    set_rule(&pool, &league("heltour", "lonewolf"), SEPARATE).await;
    let accounts = PostgresAccounts::new(pool.clone());
    let team4545 = named_league("heltour", "team4545", "Team 4545");
    let lonewolf = named_league("heltour", "lonewolf", "Lone Wolf");
    accounts
        .fill(ALICE, std::slice::from_ref(&team4545), &user_id("alice"))
        .await
        .unwrap();

    let filled = accounts
        .fill(ALICE, &[team4545, lonewolf], &user_id("alice_alt"))
        .await
        .unwrap();

    assert_eq!(filled, 1);
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([
            (league("heltour", "team4545"), user_id("alice")),
            (league("heltour", "lonewolf"), user_id("alice_alt")),
        ])
    );
}

#[sqlx::test]
async fn a_page_belongs_to_the_user_it_was_opened_for_by_their_name(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let token = PageToken::generate();

    accounts
        .open_page(&alice(), &token, Duration::from_mins(15))
        .await
        .unwrap();

    assert_eq!(accounts.page_owner(&token).await.unwrap(), Some(alice()));
}

#[sqlx::test]
async fn an_expired_page_belongs_to_nobody(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let token = PageToken::generate();

    accounts
        .open_page(&alice(), &token, Duration::ZERO)
        .await
        .unwrap();

    assert_eq!(accounts.page_owner(&token).await.unwrap(), None);
}

#[sqlx::test]
async fn a_token_no_page_was_opened_with_belongs_to_nobody(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    accounts
        .open_page(&alice(), &PageToken::generate(), Duration::from_mins(15))
        .await
        .unwrap();

    assert_eq!(
        accounts.page_owner(&PageToken::generate()).await.unwrap(),
        None
    );
}

#[sqlx::test]
async fn opening_a_page_removes_the_expired_ones(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool.clone());
    accounts
        .open_page(&alice(), &PageToken::generate(), Duration::ZERO)
        .await
        .unwrap();
    let live = PageToken::generate();

    accounts
        .open_page(&alice(), &live, Duration::from_mins(15))
        .await
        .unwrap();

    let pages: i64 = sqlx::query_scalar("SELECT count(*) FROM account_pages")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pages, 1);
    assert_eq!(accounts.page_owner(&live).await.unwrap(), Some(alice()));
}

#[sqlx::test]
async fn a_login_is_taken_once(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let state = lichess::State::new("s1");
    let login = Login {
        chat_user: alice(),
        league: named_league("heltour", "team4545", "Team 4545"),
        verifier: lichess::CodeVerifier::new("v1"),
    };
    accounts
        .start_login(&state, &login, Duration::from_mins(15))
        .await
        .unwrap();

    let first = accounts.take_login(&state).await.unwrap();
    let second = accounts.take_login(&state).await.unwrap();

    assert_eq!((first, second), (Some(login), None));
}

#[sqlx::test]
async fn an_expired_login_is_not_taken(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let state = lichess::State::new("s1");
    let login = Login {
        chat_user: alice(),
        league: named_league("heltour", "team4545", "Team 4545"),
        verifier: lichess::CodeVerifier::new("v1"),
    };
    accounts
        .start_login(&state, &login, Duration::ZERO)
        .await
        .unwrap();

    assert_eq!(accounts.take_login(&state).await.unwrap(), None);
}

#[sqlx::test]
async fn starting_a_login_removes_the_expired_ones(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool.clone());
    let login = Login {
        chat_user: alice(),
        league: named_league("heltour", "team4545", "Team 4545"),
        verifier: lichess::CodeVerifier::new("v1"),
    };
    accounts
        .start_login(&lichess::State::new("s1"), &login, Duration::ZERO)
        .await
        .unwrap();
    let live = lichess::State::new("s2");

    accounts
        .start_login(&live, &login, Duration::from_mins(15))
        .await
        .unwrap();

    let logins: i64 = sqlx::query_scalar("SELECT count(*) FROM lichess_logins")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(logins, 1);
    assert_eq!(accounts.take_login(&live).await.unwrap(), Some(login));
}

#[sqlx::test]
async fn unlinking_empties_only_that_users_slot_in_that_league(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool.clone());
    let leagues = [
        named_league("heltour", "team4545", "Team 4545"),
        named_league("heltour", "lonewolf", "Lone Wolf"),
    ];
    accounts
        .fill(ALICE, &leagues, &user_id("alice"))
        .await
        .unwrap();
    accounts.fill(BOB, &leagues, &user_id("bob")).await.unwrap();
    set_rule(
        &pool,
        &league("heltour", "team4545"),
        Rule::Unlinking(Unlinking::Allowed),
    )
    .await;

    let unlinking = accounts
        .unlink(ALICE, &league("heltour", "team4545"))
        .await
        .unwrap();

    assert_eq!(unlinking, Unlinking::Allowed);
    assert_eq!(
        (
            linked_accounts(&pool, ALICE).await,
            linked_accounts(&pool, BOB).await.len()
        ),
        (
            BTreeMap::from([(league("heltour", "lonewolf"), user_id("alice"))]),
            2
        )
    );
}

#[sqlx::test]
async fn a_shared_league_is_filled_only_with_the_account_of_the_users_other_shared_leagues(
    pool: PgPool,
) {
    fill(&pool, lonewolf(), "alice").await;

    let other = fill(&pool, team4545(), "alice_alt").await;
    let same = fill(&pool, team4545(), "alice").await;

    assert_eq!((other, same), (0, 1));
}

#[sqlx::test]
async fn another_users_accounts_do_not_limit_a_shared_league(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool.clone());
    accounts
        .fill(BOB, &[lonewolf()], &user_id("bob"))
        .await
        .unwrap();

    assert_eq!(fill(&pool, team4545(), "alice").await, 1);
}

#[sqlx::test]
async fn a_separate_league_is_filled_with_any_account(pool: PgPool) {
    set_rule(&pool, &league("heltour", "blindfold"), SEPARATE).await;
    fill(&pool, lonewolf(), "alice").await;

    assert_eq!(fill(&pool, blindfold(), "alice_blind").await, 1);
}

#[sqlx::test]
async fn the_account_of_a_separate_league_does_not_limit_the_shared_ones(pool: PgPool) {
    set_rule(&pool, &league("heltour", "blindfold"), SEPARATE).await;
    fill(&pool, blindfold(), "alice_blind").await;

    assert_eq!(fill(&pool, team4545(), "alice").await, 1);
}

#[sqlx::test]
async fn a_shared_league_takes_any_of_the_accounts_its_user_already_shares(pool: PgPool) {
    set_rule(&pool, &league("heltour", "blindfold"), SEPARATE).await;
    fill(&pool, lonewolf(), "alice").await;
    fill(&pool, blindfold(), "alice_alt").await;
    set_rule(&pool, &league("heltour", "blindfold"), SHARED).await;

    let alt = fill(&pool, team4545(), "alice_alt").await;

    assert_eq!(alt, 1);
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([
            (league("heltour", "lonewolf"), user_id("alice")),
            (league("heltour", "blindfold"), user_id("alice_alt")),
            (league("heltour", "team4545"), user_id("alice_alt")),
        ])
    );
}

#[sqlx::test]
async fn shared_leagues_filled_at_the_same_time_with_different_accounts_take_only_one(
    pool: PgPool,
) {
    let accounts = PostgresAccounts::new(pool.clone());
    let (team4545, lonewolf) = ([team4545()], [lonewolf()]);
    let (alice, alice_alt) = (user_id("alice"), user_id("alice_alt"));

    for user in 1..=20 {
        let user = ChatUserId(user);
        let (filled_alice, filled_alice_alt) = tokio::join!(
            accounts.fill(user, &team4545, &alice),
            accounts.fill(user, &lonewolf, &alice_alt),
        );

        assert_eq!(
            filled_alice.unwrap() + filled_alice_alt.unwrap(),
            1,
            "user {}",
            user.0
        );
    }
}

#[sqlx::test]
async fn a_league_with_no_rules_keeps_its_account(pool: PgPool) {
    fill(&pool, team4545(), "alice").await;

    let unlinking = PostgresAccounts::new(pool.clone())
        .unlink(ALICE, &league("heltour", "team4545"))
        .await
        .unwrap();

    assert_eq!(unlinking, Unlinking::Forbidden);
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "team4545"), user_id("alice"))])
    );
}

#[sqlx::test]
async fn a_league_that_forbids_unlinking_again_keeps_its_account(pool: PgPool) {
    let team4545_league = league("heltour", "team4545");
    set_rule(&pool, &team4545_league, Rule::Unlinking(Unlinking::Allowed)).await;
    set_rule(
        &pool,
        &team4545_league,
        Rule::Unlinking(Unlinking::Forbidden),
    )
    .await;
    fill(&pool, team4545(), "alice").await;

    let unlinking = PostgresAccounts::new(pool.clone())
        .unlink(ALICE, &league("heltour", "team4545"))
        .await
        .unwrap();

    assert_eq!(unlinking, Unlinking::Forbidden);
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "team4545"), user_id("alice"))])
    );
}

#[sqlx::test]
async fn setting_a_rule_keeps_the_leagues_other_rule(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let team4545 = league("heltour", "team4545");

    let separate = accounts.set_rule(&team4545, SEPARATE).await.unwrap();
    let allowed = accounts
        .set_rule(&team4545, Rule::Unlinking(Unlinking::Allowed))
        .await
        .unwrap();

    let both = Rules {
        accounts: Sharing::Separate,
        unlinking: Unlinking::Allowed,
    };
    assert_eq!(
        separate,
        Rules {
            accounts: Sharing::Separate,
            unlinking: Unlinking::Forbidden,
        }
    );
    assert_eq!(allowed, both);
    assert_eq!(
        accounts.rules().await.unwrap(),
        LeagueRules(BTreeMap::from([(team4545, both)]))
    );
}
