mod html;

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use serde::Deserialize;
use url::Url;

use crate::chat::ChatUser;
use crate::game_monitor::{League, league};
use crate::lichess::{self, Account, AuthorizationCode, CodeVerifier, OAuthClient};

use super::{
    Accounts, AccountsError, Config, LeagueAccount, LeagueName, LeagueRules, Login, NamedLeague,
    OpenLeagues, PageLink, PageLinks, PageToken, Sharing, Unlinking,
};

const PAGE_ROUTE: &str = "/accounts/{token}";
const UNLINK_ROUTE: &str = "/accounts/{token}/unlink";
const USE_ROUTE: &str = "/accounts/{token}/use";
const SIGNED_IN_ROUTE: &str = "/lichess/signed-in";
const SIGNED_IN_PATH: &str = "lichess/signed-in";
const LOGIN_COOKIE: &str = "arboters_lichess_login";

#[derive(Clone, Debug)]
pub struct Pages<A> {
    accounts: A,
    links: PageLinks<A>,
    lichess: lichess::Api,
    client: OAuthClient,
    login_lifetime: Duration,
    open_leagues: OpenLeagues,
}

#[derive(Debug)]
struct Row {
    league: League,
    name: LeagueName,
    slot: Slot,
}

#[derive(Debug)]
enum Slot {
    Linked {
        profile: Profile,
        unlinking: Unlinking,
    },
    Empty(Offer),
}

#[derive(Debug)]
struct Offer {
    accounts: BTreeSet<lichess::UserId>,
    sign_in: bool,
}

#[derive(Debug)]
struct UsableAccounts {
    every: BTreeSet<lichess::UserId>,
    shared: BTreeSet<lichess::UserId>,
}

impl UsableAccounts {
    fn of(linked: &BTreeMap<League, LeagueAccount>, rules: &LeagueRules) -> Self {
        Self {
            every: linked
                .values()
                .map(|linked| linked.account.clone())
                .collect(),
            shared: rules.shared_accounts(linked),
        }
    }

    fn offer_for(&self, sharing: Sharing) -> Offer {
        match sharing {
            Sharing::Shared if !self.shared.is_empty() => Offer {
                accounts: self.shared.clone(),
                sign_in: false,
            },
            Sharing::Shared | Sharing::Separate => Offer {
                accounts: self.every.clone(),
                sign_in: true,
            },
        }
    }
}

#[derive(Debug)]
struct Profile {
    account: lichess::UserId,
    url: Url,
}

#[derive(Debug, Deserialize)]
struct Choice {
    source: league::Source,
    key: league::Key,
}

impl Choice {
    fn league(self) -> League {
        League {
            source: self.source,
            key: self.key,
        }
    }
}

#[derive(Debug, Deserialize)]
struct AccountChoice {
    source: league::Source,
    key: league::Key,
    account: lichess::UserId,
}

impl AccountChoice {
    fn league(&self) -> League {
        League {
            source: self.source.clone(),
            key: self.key.clone(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct SignedIn {
    state: lichess::State,
    code: Option<AuthorizationCode>,
}

#[derive(Debug, thiserror::Error)]
enum SignInFailed {
    #[error(transparent)]
    Token(#[from] lichess::TokenError),
    #[error("Lichess did not tell which account the token belongs to")]
    Account(#[from] reqwest::Error),
}

#[derive(Debug)]
enum Outcome {
    Linked(lichess::UserId),
    AlreadyLinked,
    NotShared {
        signed_in: lichess::UserId,
        league: LeagueName,
        shared: BTreeSet<lichess::UserId>,
    },
    NotSignedIn,
    LichessFailed,
}

impl<A: Accounts> Pages<A> {
    #[must_use]
    pub fn new(
        accounts: A,
        lichess: lichess::Api,
        config: &Config,
        open_leagues: OpenLeagues,
    ) -> Self {
        Self {
            links: PageLinks::new(
                accounts.clone(),
                config.public_url.clone(),
                config.link_lifetime,
            ),
            accounts,
            lichess,
            client: OAuthClient {
                id: config.lichess_client_id.clone(),
                redirect_uri: config.public_url.join(SIGNED_IN_PATH),
            },
            login_lifetime: config.link_lifetime,
            open_leagues,
        }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(PAGE_ROUTE, get(show::<A>).post(sign_in::<A>))
            .route(UNLINK_ROUTE, post(unlink::<A>))
            .route(USE_ROUTE, post(use_account::<A>))
            .route(SIGNED_IN_ROUTE, get(signed_in::<A>))
            .with_state(self)
    }

    async fn page(&self, token: &PageToken) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        let mut linked = self.accounts.linked(owner.id).await?;
        let rules = self.accounts.rules().await?;
        let usable = UsableAccounts::of(&linked, &rules);
        let mut rows: Vec<Row> = self
            .open_leagues
            .now()
            .into_iter()
            .map(|open| {
                let slot = match linked.remove(&open.league) {
                    Some(linked) => self.linked_slot(linked.account, &rules, &open.league),
                    None => Slot::Empty(usable.offer_for(rules.of(&open.league).accounts)),
                };
                Row {
                    league: open.league,
                    name: open.name,
                    slot,
                }
            })
            .collect();
        rows.extend(
            linked
                .into_iter()
                .map(|(league, LeagueAccount { name, account })| Row {
                    slot: self.linked_slot(account, &rules, &league),
                    league,
                    name,
                }),
        );
        Ok(html::accounts(&owner, token, &rows).into_response())
    }

    fn linked_slot(&self, account: lichess::UserId, rules: &LeagueRules, league: &League) -> Slot {
        Slot::Linked {
            profile: self.profile(account),
            unlinking: rules.of(league).unlinking,
        }
    }

    fn profile(&self, account: lichess::UserId) -> Profile {
        Profile {
            url: self.lichess.profile(&account),
            account,
        }
    }

    fn open_league(&self, league: &League) -> Option<NamedLeague> {
        self.open_leagues
            .now()
            .into_iter()
            .find(|open| &open.league == league)
    }

    async fn sign_in(&self, token: &PageToken, league: League) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        let Some(open) = self.open_league(&league) else {
            tracing::info!(user = owner.id.0, league = %league, "a sign-in asked for a league that is not open for linking");
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        let authorization = self.lichess.oauth(&self.client);
        let login = Login {
            chat_user: owner,
            league: open,
            verifier: authorization.verifier,
        };
        self.accounts
            .start_login(&authorization.state, &login, self.login_lifetime)
            .await?;
        Ok((
            [(SET_COOKIE, self.login_cookie(&authorization.state))],
            Redirect::to(authorization.url.as_str()),
        )
            .into_response())
    }

    async fn unlink(&self, token: &PageToken, league: &League) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        match self.accounts.unlink(owner.id, league).await? {
            Unlinking::Allowed => Ok(Redirect::to(self.links.url(token).as_str()).into_response()),
            Unlinking::Forbidden => {
                tracing::info!(user = owner.id.0, league = %league, "an unlink was asked for in a league that forbids unlinking");
                Ok(StatusCode::FORBIDDEN.into_response())
            }
        }
    }

    async fn use_account(
        &self,
        token: &PageToken,
        choice: &AccountChoice,
    ) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        let league = choice.league();
        let Some(open) = self.open_league(&league) else {
            tracing::info!(user = owner.id.0, league = %league, "an account was offered for a league that is not open for linking");
            return Ok(StatusCode::NOT_FOUND.into_response());
        };
        if !self.has_linked(&owner, &choice.account).await? {
            tracing::info!(user = owner.id.0, lichess = %choice.account, "an account was offered that its user has not linked");
            return Ok(StatusCode::NOT_FOUND.into_response());
        }
        self.accounts
            .fill(owner.id, std::slice::from_ref(&open), &choice.account)
            .await?;
        Ok(Redirect::to(self.links.url(token).as_str()).into_response())
    }

    async fn has_linked(
        &self,
        owner: &ChatUser,
        account: &lichess::UserId,
    ) -> Result<bool, AccountsError> {
        Ok(self
            .accounts
            .linked(owner.id)
            .await?
            .values()
            .any(|linked| &linked.account == account))
    }

    fn login_cookie(&self, state: &lichess::State) -> String {
        format!(
            "{}={}; Path={}; Max-Age={}; HttpOnly; Secure; SameSite=Lax",
            login_cookie_name(state),
            state.as_ref(),
            self.client.redirect_uri.path(),
            self.login_lifetime.as_secs()
        )
    }

    async fn finish_sign_in(
        &self,
        signed_in: SignedIn,
        browser: &HeaderMap,
    ) -> Result<Response, AccountsError> {
        if !started_in(browser, &signed_in.state) {
            tracing::info!("a sign-in came back to a browser that did not start it");
            return Ok(expired());
        }
        let Some(login) = self.accounts.take_login(&signed_in.state).await? else {
            return Ok(expired());
        };
        let outcome = match signed_in.code {
            None => Outcome::NotSignedIn,
            Some(code) => self.link(&login, &code).await?,
        };
        let back = self.link_back(&login.chat_user).await;
        Ok(html::outcome(&outcome, &login.chat_user, back.as_ref()).into_response())
    }

    async fn link_back(&self, chat_user: &ChatUser) -> Option<PageLink> {
        self.links
            .new_link(chat_user)
            .await
            .inspect_err(|error| {
                tracing::error!(error = %error, cause = ?std::error::Error::source(error), user = chat_user.id.0, "could not open a page to link back to after a sign-in");
            })
            .ok()
    }

    async fn link(
        &self,
        login: &Login,
        code: &AuthorizationCode,
    ) -> Result<Outcome, AccountsError> {
        let account = match self.account_signed_in(code, &login.verifier).await {
            Ok(account) => account,
            Err(error) => {
                tracing::warn!(error = %error, user = login.chat_user.id.0, "could not read the Lichess account a user signed in with");
                return Ok(Outcome::LichessFailed);
            }
        };
        let filled = self
            .accounts
            .fill(
                login.chat_user.id,
                std::slice::from_ref(&login.league),
                &account.id,
            )
            .await?;
        if filled > 0 {
            return Ok(Outcome::Linked(account.id));
        }
        self.why_not_linked(login, account.id).await
    }

    async fn why_not_linked(
        &self,
        login: &Login,
        signed_in: lichess::UserId,
    ) -> Result<Outcome, AccountsError> {
        let linked = self.accounts.linked(login.chat_user.id).await?;
        if linked.contains_key(&login.league.league) {
            return Ok(Outcome::AlreadyLinked);
        }
        let rules = self.accounts.rules().await?;
        Ok(Outcome::NotShared {
            signed_in,
            league: login.league.name.clone(),
            shared: rules.shared_accounts(&linked),
        })
    }

    async fn account_signed_in(
        &self,
        code: &AuthorizationCode,
        verifier: &CodeVerifier,
    ) -> Result<Account, SignInFailed> {
        let token = self.lichess.token(&self.client, code, verifier).await?;
        let account = self.lichess.account(&token).await;
        if let Err(error) = self.lichess.delete_token(&token).await {
            tracing::warn!(error = %error, "could not revoke the Lichess token of a user who signed in");
        }
        Ok(account?)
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

async fn sign_in<A: Accounts>(
    State(pages): State<Pages<A>>,
    Path(token): Path<PageToken>,
    Form(choice): Form<Choice>,
) -> Response {
    pages
        .sign_in(&token, choice.league())
        .await
        .unwrap_or_else(|error| failed(&error))
}

async fn unlink<A: Accounts>(
    State(pages): State<Pages<A>>,
    Path(token): Path<PageToken>,
    Form(choice): Form<Choice>,
) -> Response {
    pages
        .unlink(&token, &choice.league())
        .await
        .unwrap_or_else(|error| failed(&error))
}

async fn use_account<A: Accounts>(
    State(pages): State<Pages<A>>,
    Path(token): Path<PageToken>,
    Form(choice): Form<AccountChoice>,
) -> Response {
    pages
        .use_account(&token, &choice)
        .await
        .unwrap_or_else(|error| failed(&error))
}

async fn signed_in<A: Accounts>(
    State(pages): State<Pages<A>>,
    browser: HeaderMap,
    Query(signed_in): Query<SignedIn>,
) -> Response {
    pages
        .finish_sign_in(signed_in, &browser)
        .await
        .unwrap_or_else(|error| failed(&error))
}

fn started_in(browser: &HeaderMap, state: &lichess::State) -> bool {
    browser
        .get_all(COOKIE)
        .iter()
        .filter_map(|cookies| cookies.to_str().ok())
        .flat_map(|cookies| cookies.split(';'))
        .filter_map(|cookie| cookie.trim().split_once('='))
        .any(|(name, value)| name == login_cookie_name(state) && value == state.as_ref())
}

fn login_cookie_name(state: &lichess::State) -> String {
    format!("{LOGIN_COOKIE}_{}", state.as_ref())
}

fn expired() -> Response {
    (StatusCode::NOT_FOUND, html::expired()).into_response()
}

fn failed(error: &AccountsError) -> Response {
    tracing::error!(error = %error, cause = ?std::error::Error::source(error), "could not answer on an account page");
    (StatusCode::INTERNAL_SERVER_ERROR, html::failed()).into_response()
}

#[cfg(test)]
mod tests;
