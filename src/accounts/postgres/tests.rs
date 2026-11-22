use sqlx::PgPool;

use super::*;
use crate::testing::{league, linked_accounts, named_league, user_id};

const ALICE: ChatUserId = ChatUserId(23);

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
