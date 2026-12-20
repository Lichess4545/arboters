use sqlx::PgPool;

use super::*;
use crate::testing::{chat_user, league, linked_accounts, named_league, user_id};

const ALICE: ChatUserId = ChatUserId(23);
const BOB: ChatUserId = ChatUserId(24);

fn alice() -> ChatUser {
    chat_user(ALICE, "Alice")
}

#[sqlx::test]
async fn filling_links_the_account_to_each_empty_slot_and_leaves_the_filled_ones(pool: PgPool) {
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

    accounts
        .unlink(ALICE, &league("heltour", "team4545"))
        .await
        .unwrap();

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
