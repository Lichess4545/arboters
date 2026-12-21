mod html;

use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use kameo::actor::Recipient;
use serde::Deserialize;

use crate::chat::{ChatUser, ChatUserId};
use crate::game_monitor::{League, league};
use crate::lichess::{self, Account, AuthorizationCode, CodeVerifier, OAuthClient};
use crate::telemetry::cause_of;

use super::{
    Accounts, AccountsError, ChatAccounts, Choice, Config, LinkOutcome, Linking, LinkingProgress,
    LinkingStep, Login, NamedLeague, NewLink, OpenLeagues, PageLink, PageLinks, PageToken, Slot,
    UnlinkOutcome,
};

const PAGE_ROUTE: &str = "/accounts/{token}";
const UNLINK_ROUTE: &str = "/accounts/{token}/unlink";
const USE_ROUTE: &str = "/accounts/{token}/use";
const SIGNED_IN_ROUTE: &str = "/lichess/signed-in";
const SIGNED_IN_PATH: &str = "lichess/signed-in";
const LOGIN_COOKIE: &str = "arboters_lichess_login";

#[derive(Clone, Debug)]
pub struct Pages<A, C> {
    accounts: A,
    linking: Linking<A, C>,
    links: PageLinks<A>,
    lichess: lichess::Api,
    client: OAuthClient,
    login_lifetime: Duration,
    open_leagues: OpenLeagues,
    progress: Recipient<LinkingProgress>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "slot", rename_all = "snake_case")]
enum SlotForm {
    Shared,
    Separate {
        source: league::Source,
        key: league::Key,
    },
}

impl From<SlotForm> for Slot {
    fn from(form: SlotForm) -> Self {
        match form {
            SlotForm::Shared => Self::Shared,
            SlotForm::Separate { source, key } => Self::Separate(League { source, key }),
        }
    }
}

#[derive(Debug, Deserialize)]
struct UseForm {
    #[serde(flatten)]
    slot: SlotForm,
    account: lichess::UserId,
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
    Link(LinkOutcome),
    NotSignedIn,
    LichessFailed,
}

impl<A: Accounts, C: ChatAccounts> Pages<A, C> {
    #[must_use]
    pub fn new(
        accounts: A,
        linking: Linking<A, C>,
        lichess: lichess::Api,
        config: &Config,
        open_leagues: OpenLeagues,
        progress: Recipient<LinkingProgress>,
    ) -> Self {
        Self {
            links: PageLinks::new(
                accounts.clone(),
                config.public_url.clone(),
                config.link_lifetime,
            ),
            accounts,
            linking,
            lichess,
            client: OAuthClient {
                id: config.lichess_client_id.clone(),
                redirect_uri: config.public_url.join(SIGNED_IN_PATH),
            },
            login_lifetime: config.link_lifetime,
            open_leagues,
            progress,
        }
    }

    pub fn router(self) -> Router {
        Router::new()
            .route(PAGE_ROUTE, get(show::<A, C>).post(sign_in::<A, C>))
            .route(UNLINK_ROUTE, post(unlink::<A, C>))
            .route(USE_ROUTE, post(use_account::<A, C>))
            .route(SIGNED_IN_ROUTE, get(signed_in::<A, C>))
            .with_state(self)
    }

    async fn page(&self, token: &PageToken) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        let page = self
            .linking
            .page(owner.id, &self.open_leagues.now())
            .await?;
        Ok(html::accounts(&owner, token, &page, &self.lichess).into_response())
    }

    async fn sign_in(&self, token: &PageToken, slot: Slot) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        let authorization = self.lichess.oauth(&self.client);
        let login = Login {
            chat_user: owner,
            slot,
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

    async fn unlink(&self, token: &PageToken, slot: &Slot) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        let open = self.open_leagues.now();
        match self.linking.unlink(owner.id, slot, &open).await? {
            UnlinkOutcome::Unlinked { .. } | UnlinkOutcome::NotLinked => Ok(self.back_to(token)),
            UnlinkOutcome::Forbidden => {
                tracing::info!(
                    chat_user_id = owner.id.0,
                    league_source = slot.league().map(|league| display(&league.source)),
                    league_key = slot.league().map(|league| display(&league.key)),
                    "an unlink was asked for that the leagues forbid"
                );
                Ok(StatusCode::FORBIDDEN.into_response())
            }
        }
    }

    async fn use_account(
        &self,
        token: &PageToken,
        form: UseForm,
    ) -> Result<Response, AccountsError> {
        let Some(owner) = self.accounts.page_owner(token).await? else {
            return Ok(expired());
        };
        let slot = form.slot.into();
        let open = self.open_leagues.now();
        match self
            .link_slot(owner.id, &slot, &Choice::Use(form.account), &open)
            .await?
        {
            LinkOutcome::Linked(_) | LinkOutcome::AlreadyLinked => Ok(self.back_to(token)),
            LinkOutcome::NotOffered | LinkOutcome::OwnedByAnother => {
                tracing::info!(
                    chat_user_id = owner.id.0,
                    league_source = slot.league().map(|league| display(&league.source)),
                    league_key = slot.league().map(|league| display(&league.key)),
                    "an account was used that the page did not offer"
                );
                Ok(StatusCode::NOT_FOUND.into_response())
            }
            refused @ (LinkOutcome::OwnedByAnotherOnLeagueSite(_)
            | LinkOutcome::OldSlackAccountOnLeagueSite(_)
            | LinkOutcome::LeagueSiteUnavailable) => {
                Ok(self.outcome(&Outcome::Link(refused), &slot, &owner).await)
            }
        }
    }

    fn back_to(&self, token: &PageToken) -> Response {
        Redirect::to(self.links.url(token).as_str()).into_response()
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
        Ok(self.outcome(&outcome, &login.slot, &login.chat_user).await)
    }

    async fn outcome(&self, outcome: &Outcome, slot: &Slot, owner: &ChatUser) -> Response {
        let back = self.link_back(owner).await;
        html::outcome(outcome, slot, owner, back.as_ref()).into_response()
    }

    async fn link_back(&self, chat_user: &ChatUser) -> Option<PageLink> {
        self.links
            .new_link(chat_user)
            .await
            .inspect_err(|error| {
                tracing::error!(error = %error, error.cause = cause_of(error), chat_user_id = chat_user.id.0, "could not open a page to link back to after a sign-in");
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
                tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = login.chat_user.id.0, "could not read the Lichess account a user signed in with");
                return Ok(Outcome::LichessFailed);
            }
        };
        let open = self.open_leagues.now();
        let outcome = self
            .link_slot(
                login.chat_user.id,
                &login.slot,
                &Choice::SignedInAs(account.id),
                &open,
            )
            .await?;
        Ok(Outcome::Link(outcome))
    }

    async fn link_slot(
        &self,
        chat_user: ChatUserId,
        slot: &Slot,
        choice: &Choice,
        open: &[NamedLeague],
    ) -> Result<LinkOutcome, AccountsError> {
        let outcome = self.linking.link(chat_user, slot, choice, open).await?;
        if let LinkOutcome::Linked(NewLink::Shared(_)) = outcome {
            self.report_shared_link(chat_user).await;
        }
        Ok(outcome)
    }

    async fn report_shared_link(&self, chat_user: ChatUserId) {
        let progress = LinkingProgress {
            chat_user,
            step: LinkingStep::LinkedSharedAccount,
        };
        if let Err(error) = self.progress.tell(progress).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = chat_user.0, "could not report a linked shared account");
        }
    }

    async fn account_signed_in(
        &self,
        code: &AuthorizationCode,
        verifier: &CodeVerifier,
    ) -> Result<Account, SignInFailed> {
        let token = self.lichess.token(&self.client, code, verifier).await?;
        let account = self.lichess.account(&token).await;
        if let Err(error) = self.lichess.delete_token(&token).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), "could not revoke the Lichess token of a user who signed in");
        }
        Ok(account?)
    }
}

async fn show<A: Accounts, C: ChatAccounts>(
    State(pages): State<Pages<A, C>>,
    Path(token): Path<PageToken>,
) -> Response {
    pages
        .page(&token)
        .await
        .unwrap_or_else(|error| failed(&error))
}

async fn sign_in<A: Accounts, C: ChatAccounts>(
    State(pages): State<Pages<A, C>>,
    Path(token): Path<PageToken>,
    Form(slot): Form<SlotForm>,
) -> Response {
    pages
        .sign_in(&token, slot.into())
        .await
        .unwrap_or_else(|error| failed(&error))
}

async fn unlink<A: Accounts, C: ChatAccounts>(
    State(pages): State<Pages<A, C>>,
    Path(token): Path<PageToken>,
    Form(slot): Form<SlotForm>,
) -> Response {
    pages
        .unlink(&token, &slot.into())
        .await
        .unwrap_or_else(|error| failed(&error))
}

async fn use_account<A: Accounts, C: ChatAccounts>(
    State(pages): State<Pages<A, C>>,
    Path(token): Path<PageToken>,
    Form(form): Form<UseForm>,
) -> Response {
    pages
        .use_account(&token, form)
        .await
        .unwrap_or_else(|error| failed(&error))
}

async fn signed_in<A: Accounts, C: ChatAccounts>(
    State(pages): State<Pages<A, C>>,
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
    tracing::error!(error = %error, error.cause = cause_of(error), "could not answer on an account page");
    (StatusCode::INTERNAL_SERVER_ERROR, html::failed()).into_response()
}

#[cfg(test)]
mod tests;
