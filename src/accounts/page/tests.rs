use std::time::Duration;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use sqlx::PgPool;
use tower::ServiceExt;

use super::*;
use crate::accounts::PostgresAccounts;
use crate::chat::ChatUserId;
use crate::testing::{chat_user, named_league, user_id};

const ALICE: ChatUserId = ChatUserId(23);

fn pages(pool: &PgPool) -> Pages<PostgresAccounts> {
    Pages::new(
        PostgresAccounts::new(pool.clone()),
        OpenLeagues::new(|| vec![named_league("heltour", "team4545", "Team 4545")]),
    )
}

async fn open_page(pool: &PgPool, lifetime: Duration) -> PageToken {
    let token = PageToken::generate();
    PostgresAccounts::new(pool.clone())
        .open_page(&chat_user(ALICE, "Alice"), &token, lifetime)
        .await
        .unwrap();
    token
}

async fn get(pool: &PgPool, token: &PageToken) -> (StatusCode, String) {
    let request = Request::get(format!("/accounts/{token}"))
        .body(Body::empty())
        .unwrap();
    let response = pages(pool).router().oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[sqlx::test]
async fn a_page_shows_every_open_league_and_every_linked_one_by_the_name_it_was_linked_with(
    pool: PgPool,
) {
    PostgresAccounts::new(pool.clone())
        .fill(
            ALICE,
            &[named_league("spreadsheet", "summer", "Summer Swiss")],
            &user_id("alice"),
        )
        .await
        .unwrap();
    let token = open_page(&pool, Duration::from_mins(15)).await;

    let (status, body) = get(&pool, &token).await;

    assert_eq!(status, StatusCode::OK);
    assert!(
        body.contains("<h2>Lichess accounts of Alice</h2>"),
        "{body}"
    );
    assert!(
        body.contains("<td>Team 4545</td><td>Not linked</td>"),
        "{body}"
    );
    assert!(
        body.contains("<td>Summer Swiss</td><td>alice</td>"),
        "{body}"
    );
}

#[sqlx::test]
async fn an_expired_page_is_not_found(pool: PgPool) {
    let token = open_page(&pool, Duration::ZERO).await;

    let (status, _) = get(&pool, &token).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn a_token_of_no_page_is_not_found(pool: PgPool) {
    open_page(&pool, Duration::from_mins(15)).await;

    let (status, _) = get(&pool, &PageToken::generate()).await;

    assert_eq!(status, StatusCode::NOT_FOUND);
}
