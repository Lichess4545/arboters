use sqlx::PgPool;

use super::*;
use crate::accounts::PostgresAccounts;
use crate::chat::ChatUserId;
use crate::testing::{chat_user, page_owner, public_url};

const ALICE: ChatUserId = ChatUserId(23);

fn alice() -> ChatUser {
    chat_user(ALICE, "Alice")
}

#[sqlx::test]
async fn a_new_link_opens_a_page_of_its_user_under_the_public_url(pool: PgPool) {
    let links = PageLinks::new(
        PostgresAccounts::new(pool.clone()),
        public_url(),
        Duration::from_mins(15),
    );

    let link = links.new_link(&alice()).await.unwrap();

    assert!(
        link.url
            .as_str()
            .starts_with("https://arboters.example.com/bot/accounts/")
    );
    assert_eq!(page_owner(&pool, link.url.as_str()).await, Some(alice()));
}

#[sqlx::test]
async fn every_link_has_its_own_token(pool: PgPool) {
    let links = PageLinks::new(
        PostgresAccounts::new(pool),
        public_url(),
        Duration::from_mins(15),
    );

    let first = links.new_link(&alice()).await.unwrap();
    let second = links.new_link(&alice()).await.unwrap();

    assert_ne!(first.url, second.url);
}
