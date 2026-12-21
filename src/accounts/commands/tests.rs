use std::time::Duration;

use sqlx::PgPool;

use super::*;
use crate::accounts::PostgresAccounts;
use crate::chat::ChatUserId;
use crate::testing::{chat_user, direct, page_owner, public_url, topic};

const ALICE: ChatUserId = ChatUserId(23);

fn command(reply_to: Conversation) -> LinkCommand {
    LinkCommand {
        sender: chat_user(ALICE, "Alice"),
        reply_to,
        action: Action::Link,
    }
}

async fn answer(pool: &PgPool, command: LinkCommand) -> String {
    let links = PageLinks::new(
        PostgresAccounts::new(pool.clone()),
        public_url(),
        Duration::from_mins(15),
    );
    let Handling::Answered(reply) = LinkCommands::new(links).answer(command).await else {
        panic!("link commands did not answer");
    };
    reply.markdown().to_owned()
}

#[test]
fn link_is_read_in_plain_wording_and_with_small_typos() {
    for written in [
        "link",
        "Link my account",
        "link my lichess account",
        "link accounts",
        "lnik my acount",
    ] {
        assert_eq!(parse(written), Some(Action::Link), "{written}");
    }
}

#[test]
fn other_words_after_link_are_not_a_link_command() {
    for written in ["linked", "link the game", "subscription list", ""] {
        assert_eq!(parse(written), None, "{written}");
    }
}

#[sqlx::test]
async fn link_in_a_direct_message_answers_with_a_link_to_the_senders_page(pool: PgPool) {
    let answer = answer(&pool, command(direct(ALICE))).await;

    assert_eq!(
        page_owner(&pool, &answer).await,
        Some(chat_user(ALICE, "Alice"))
    );
}

#[sqlx::test]
async fn link_outside_a_direct_message_asks_for_one_instead_of_a_link(pool: PgPool) {
    let answer = answer(&pool, command(topic("general", "links"))).await;

    assert_eq!(answer, DIRECT_ONLY);
}
