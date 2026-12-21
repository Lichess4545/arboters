use serde_json::json;

use super::*;
use crate::commands::Proposer;

const REPLY: MessageId = MessageId(5000);
const ALICE: ChatUserId = ChatUserId(23);
const BOB: ChatUserId = ChatUserId(24);
const LIFETIME: Duration = Duration::from_hours(1);

fn proposals(proposed: &str) -> Vec<Proposal> {
    vec![Proposal::new(Proposer::new("scheduling"), json!(proposed))]
}

fn replied(proposed: &str) -> Replied {
    Replied {
        reply: REPLY,
        confirmer: ALICE,
        proposals: proposals(proposed),
    }
}

const fn by(confirmer: ChatUserId) -> Confirm {
    Confirm {
        reply: REPLY,
        confirmer,
    }
}

#[sqlx::test]
async fn a_proposal_is_taken_once_by_its_confirmer(pool: PgPool) {
    let confirmations = PostgresConfirmations::new(pool);
    confirmations
        .propose(&replied("alice vs bob"), LIFETIME)
        .await
        .unwrap();

    let first = confirmations.take(by(ALICE)).await.unwrap();
    let second = confirmations.take(by(ALICE)).await.unwrap();

    assert_eq!(first, Some(proposals("alice vs bob")));
    assert_eq!(second, None);
}

#[sqlx::test]
async fn someone_else_takes_nothing_and_leaves_the_proposal_to_its_confirmer(pool: PgPool) {
    let confirmations = PostgresConfirmations::new(pool);
    confirmations
        .propose(&replied("alice vs bob"), LIFETIME)
        .await
        .unwrap();

    let by_bob = confirmations.take(by(BOB)).await.unwrap();
    let by_alice = confirmations.take(by(ALICE)).await.unwrap();

    assert_eq!(by_bob, None);
    assert_eq!(by_alice, Some(proposals("alice vs bob")));
}

#[sqlx::test]
async fn an_expired_proposal_is_not_taken(pool: PgPool) {
    let confirmations = PostgresConfirmations::new(pool);
    confirmations
        .propose(&replied("alice vs bob"), Duration::ZERO)
        .await
        .unwrap();

    assert_eq!(confirmations.take(by(ALICE)).await.unwrap(), None);
}

#[sqlx::test]
async fn proposing_again_for_a_reply_replaces_its_proposals(pool: PgPool) {
    let confirmations = PostgresConfirmations::new(pool);
    confirmations
        .propose(&replied("alice vs bob"), Duration::ZERO)
        .await
        .unwrap();

    confirmations
        .propose(&replied("alice vs carol"), LIFETIME)
        .await
        .unwrap();

    assert_eq!(
        confirmations.take(by(ALICE)).await.unwrap(),
        Some(proposals("alice vs carol"))
    );
}

#[sqlx::test]
async fn a_withdrawn_proposal_is_not_taken(pool: PgPool) {
    let confirmations = PostgresConfirmations::new(pool);
    confirmations
        .propose(&replied("alice vs bob"), LIFETIME)
        .await
        .unwrap();

    confirmations.withdraw(REPLY).await.unwrap();

    assert_eq!(confirmations.take(by(ALICE)).await.unwrap(), None);
}

#[sqlx::test]
async fn proposing_removes_the_expired_proposals(pool: PgPool) {
    let confirmations = PostgresConfirmations::new(pool.clone());
    confirmations
        .propose(
            &Replied {
                reply: MessageId(4999),
                ..replied("alice vs bob")
            },
            Duration::ZERO,
        )
        .await
        .unwrap();

    confirmations
        .propose(&replied("alice vs carol"), LIFETIME)
        .await
        .unwrap();

    let pending: i64 = sqlx::query_scalar("SELECT count(*) FROM pending_confirmations")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pending, 1);
}
