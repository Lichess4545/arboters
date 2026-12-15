mod html;

use axum::Router;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;

use crate::lichess;

use super::{Accounts, AccountsError, LeagueAccount, LeagueName, OpenLeagues, PageToken};

const PAGE_ROUTE: &str = "/accounts/{token}";

#[derive(Clone, Debug)]
pub struct Pages<A> {
    accounts: A,
    open_leagues: OpenLeagues,
}

#[derive(Debug)]
struct Row {
    name: LeagueName,
    account: Option<lichess::UserId>,
}

impl<A: Accounts> Pages<A> {
    #[must_use]
    pub const fn new(accounts: A, open_leagues: OpenLeagues) -> Self {
        Self {
            accounts,
            open_leagues,
        }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(PAGE_ROUTE, get(show::<A>))
            .with_state(self)
    }

    async fn page(&self, token: &PageToken) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        let mut linked = self.accounts.linked(owner.id).await?;
        let mut rows: Vec<Row> = self
            .open_leagues
            .now()
            .into_iter()
            .map(|open| Row {
                account: linked.remove(&open.league).map(|linked| linked.account),
                name: open.name,
            })
            .collect();
        rows.extend(
            linked
                .into_values()
                .map(|LeagueAccount { name, account }| Row {
                    name,
                    account: Some(account),
                }),
        );
        Ok(html::accounts(&owner, &rows).into_response())
    }
}

async fn show<A: Accounts>(
    State(pages): State<Pages<A>>,
    Path(token): Path<PageToken>,
) -> Response {
    pages
        .page(&token)
        .await
        .unwrap_or_else(|error| failed(&error))
}

fn expired() -> Response {
    (StatusCode::NOT_FOUND, html::expired()).into_response()
}

fn failed(error: &AccountsError) -> Response {
    tracing::error!(error = %error, cause = ?std::error::Error::source(error), "could not show an account page");
    (StatusCode::INTERNAL_SERVER_ERROR, html::failed()).into_response()
}

#[cfg(test)]
mod tests;
