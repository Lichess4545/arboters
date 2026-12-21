use sqlx::PgPool;

use super::*;

const NEWCOMER: ChatUserId = ChatUserId(23);

#[sqlx::test]
async fn a_user_with_no_saved_sign_up_has_neither_an_announcement_nor_a_linking(pool: PgPool) {
    let sign_ups = PostgresSignUps::new(pool);

    assert_eq!(sign_ups.sign_up(NEWCOMER).await.unwrap(), SignUp::default());
}

#[sqlx::test]
async fn a_saved_sign_up_replaces_the_one_before(pool: PgPool) {
    let sign_ups = PostgresSignUps::new(pool);
    let waiting = SignUp {
        announcement: None,
        linking: Some(Linking::Waiting),
    };
    let announced = SignUp {
        announcement: Some(MessageId(4545)),
        linking: Some(Linking::ByHand),
    };

    sign_ups.save(NEWCOMER, waiting).await.unwrap();
    sign_ups.save(NEWCOMER, announced).await.unwrap();

    assert_eq!(sign_ups.sign_up(NEWCOMER).await.unwrap(), announced);
}
