use std::collections::BTreeMap;

use axum::body::{Body, to_bytes};
use axum::http::Request;
use axum::http::header::{CONTENT_TYPE, COOKIE, HeaderName, LOCATION, SET_COOKIE};
use oauth2::{PkceCodeChallenge, PkceCodeVerifier};
use sqlx::PgPool;
use tower::ServiceExt;
use url::Url;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::accounts::{NamedLeague, PostgresAccounts, Rule, Sharing, Unlinking};
use crate::chat::ChatUserId;
use crate::game_monitor::{http_client, http_client_without_redirects};
use crate::testing::{
    accounts_config, chat_user, league, linked_accounts, named_league, page_owner, public_url,
    set_rule, user_id,
};

const ALICE: ChatUserId = ChatUserId(23);
const BOB: ChatUserId = ChatUserId(24);

fn alice() -> ChatUser {
    chat_user(ALICE, "Alice")
}
const LIFETIME: Duration = Duration::from_mins(15);
const TEAM4545: &str = "source=heltour&key=team4545";
const SEPARATE: Rule = Rule::Accounts(Sharing::Separate);
const UNLINKING_ALLOWED: Rule = Rule::Unlinking(Unlinking::Allowed);

fn team4545() -> NamedLeague {
    named_league("heltour", "team4545", "Team 4545")
}

async fn lichess_signing_in(account: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/token"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"token_type": "Bearer", "access_token": "lio_user", "expires_in": 31536000}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/account"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(format!(r#"{{"id": "{account}"}}"#)),
        )
        .mount(&server)
        .await;
    Mock::given(method("DELETE"))
        .and(path("/api/token"))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    server
}

struct Answer {
    status: StatusCode,
    location: Option<Url>,
    cookie: Option<String>,
    body: String,
}

struct SignIn {
    state: String,
    cookie: String,
    lichess: Url,
}

struct Site {
    pool: PgPool,
    lichess: MockServer,
    lifetime: Duration,
    open_leagues: Vec<NamedLeague>,
}

impl Site {
    async fn new(pool: &PgPool) -> Self {
        Self {
            pool: pool.clone(),
            lichess: lichess_signing_in("alice").await,
            lifetime: LIFETIME,
            open_leagues: vec![team4545()],
        }
    }

    fn router(&self) -> Router {
        let lichess = lichess::Api::new(
            http_client().unwrap(),
            http_client_without_redirects().unwrap(),
            &Url::parse(&self.lichess.uri()).unwrap(),
            None,
        );
        Pages::new(
            PostgresAccounts::new(self.pool.clone()),
            lichess,
            &accounts_config(self.lifetime),
            OpenLeagues::new({
                let open_leagues = self.open_leagues.clone();
                move || open_leagues.clone()
            }),
        )
        .router()
    }

    async fn open_page(&self) -> PageToken {
        self.open_page_of(&alice()).await
    }

    async fn open_page_of(&self, user: &ChatUser) -> PageToken {
        let token = PageToken::generate();
        PostgresAccounts::new(self.pool.clone())
            .open_page(user, &token, self.lifetime)
            .await
            .unwrap();
        token
    }

    async fn send(&self, request: Request<Body>) -> Answer {
        let response = self.router().oneshot(request).await.unwrap();
        let location = header(&response, LOCATION).map(|location| Url::parse(&location).unwrap());
        let cookie = header(&response, SET_COOKIE)
            .and_then(|cookie| cookie.split(';').next().map(str::to_owned));
        let status = response.status();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        Answer {
            status,
            location,
            cookie,
            body: String::from_utf8(body.to_vec()).unwrap(),
        }
    }

    async fn get(&self, uri: &str) -> Answer {
        self.send(Request::get(uri).body(Body::empty()).unwrap())
            .await
    }

    async fn post(&self, uri: &str, form: &str) -> Answer {
        let request = Request::post(uri)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(form.to_owned()))
            .unwrap();
        self.send(request).await
    }

    async fn sign_in(&self, token: &PageToken, form: &str) -> Answer {
        self.post(&format!("/accounts/{token}"), form).await
    }

    async fn unlink(&self, token: &PageToken, form: &str) -> Answer {
        self.post(&format!("/accounts/{token}/unlink"), form).await
    }

    async fn use_account(&self, token: &PageToken, form: &str) -> Answer {
        self.post(&format!("/accounts/{token}/use"), form).await
    }

    async fn start_sign_in(&self, form: &str) -> SignIn {
        let token = self.open_page().await;
        let answer = self.sign_in(&token, form).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER);
        let lichess = answer.location.unwrap();
        SignIn {
            state: query_value(&lichess, "state"),
            cookie: answer.cookie.unwrap(),
            lichess,
        }
    }

    async fn come_back(&self, state: &str, cookie: Option<&str>) -> Answer {
        let request = Request::get(format!("/lichess/signed-in?code=liu_code&state={state}"));
        let request = match cookie {
            Some(cookie) => request.header(COOKIE, cookie),
            None => request,
        };
        self.send(request.body(Body::empty()).unwrap()).await
    }

    async fn finish(&self, sign_in: &SignIn) -> Answer {
        self.come_back(&sign_in.state, Some(&sign_in.cookie)).await
    }

    async fn requests_to(&self, http_method: &str, at: &str) -> Vec<wiremock::Request> {
        self.lichess
            .received_requests()
            .await
            .unwrap()
            .into_iter()
            .filter(|request| request.method.as_str() == http_method && request.url.path() == at)
            .collect()
    }
}

fn browser_keeping(cookies: &[&str]) -> String {
    let mut jar: BTreeMap<&str, &str> = BTreeMap::new();
    for cookie in cookies {
        let (name, value) = cookie.split_once('=').unwrap();
        jar.insert(name, value);
    }
    jar.iter()
        .map(|(name, value)| format!("{name}={value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn header(response: &Response, name: HeaderName) -> Option<String> {
    response
        .headers()
        .get(name)
        .map(|value| value.to_str().unwrap().to_owned())
}

fn query_value(url: &Url, key: &str) -> String {
    url.query_pairs()
        .find_map(|(name, value)| (name == key).then(|| value.into_owned()))
        .unwrap()
}

async fn link(pool: &PgPool, user: ChatUserId, league: NamedLeague, account: &str) {
    PostgresAccounts::new(pool.clone())
        .fill(user, &[league], &user_id(account))
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_page_shows_every_open_league_and_every_linked_one_by_the_name_it_was_linked_with(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    link(
        &pool,
        ALICE,
        named_league("spreadsheet", "summer", "Summer Swiss"),
        "alice",
    )
    .await;
    let token = site.open_page().await;

    let page = site.get(&format!("/accounts/{token}")).await;

    assert_eq!(page.status, StatusCode::OK);
    let body = page.body;
    assert!(
        body.contains("<h1>Lichess accounts of Alice</h1>"),
        "{body}"
    );
    assert!(body.contains("<td>Team 4545</td>"), "{body}");
    assert!(body.contains("<td>Summer Swiss</td><td><a href="), "{body}");
}

#[sqlx::test]
async fn a_page_offers_a_sign_in_for_each_empty_open_league_and_an_unlink_for_each_linked_one(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    set_rule(&pool, &league("spreadsheet", "summer"), SEPARATE).await;
    set_rule(&pool, &league("spreadsheet", "summer"), UNLINKING_ALLOWED).await;
    link(
        &pool,
        ALICE,
        named_league("spreadsheet", "summer", "Summer Swiss"),
        "alice",
    )
    .await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert_eq!(body.matches(r#"<form method="post">"#).count(), 1, "{body}");
    assert_eq!(body.matches("/unlink\"").count(), 1, "{body}");
    assert!(
        body.contains("To change an account, unlink it first."),
        "{body}"
    );
    assert!(
        body.contains(r#"<form method="post"><input type="hidden" name="source" value="heltour"><input type="hidden" name="key" value="team4545">"#),
        "{body}"
    );
    assert!(
        body.contains(&format!(r#"<form method="post" action="{token}/unlink"><input type="hidden" name="source" value="spreadsheet"><input type="hidden" name="key" value="summer">"#)),
        "{body}"
    );
}

#[sqlx::test]
async fn an_expired_page_is_not_found(pool: PgPool) {
    let site = Site {
        lifetime: Duration::ZERO,
        ..Site::new(&pool).await
    };
    let token = site.open_page().await;

    let page = site.get(&format!("/accounts/{token}")).await;

    assert_eq!(page.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn a_token_of_no_page_neither_shows_one_nor_signs_in(pool: PgPool) {
    let site = Site::new(&pool).await;
    site.open_page().await;
    let unknown = PageToken::generate();

    let page = site.get(&format!("/accounts/{unknown}")).await;
    let sign_in = site.sign_in(&unknown, TEAM4545).await;

    assert_eq!(
        (page.status, sign_in.status, sign_in.location),
        (StatusCode::NOT_FOUND, StatusCode::NOT_FOUND, None)
    );
}

#[sqlx::test]
async fn signing_in_for_a_league_links_the_lichess_account_to_that_league(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(TEAM4545).await;

    let finished = site.finish(&sign_in).await;

    assert_eq!(finished.status, StatusCode::OK, "{}", finished.body);
    assert!(
        finished
            .body
            .contains("Your Lichess account alice is linked to Alice."),
        "{}",
        finished.body
    );
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "team4545"), user_id("alice"))])
    );
    assert_eq!(site.requests_to("DELETE", "/api/token").await.len(), 1);
}

#[sqlx::test]
async fn signing_in_proves_the_login_with_the_verifier_of_the_challenge_sent_to_lichess(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(TEAM4545).await;

    site.finish(&sign_in).await;

    let [exchange] = &site.requests_to("POST", "/api/token").await[..] else {
        panic!("expected one token exchange");
    };
    let sent: BTreeMap<String, String> = url::form_urlencoded::parse(&exchange.body)
        .into_owned()
        .collect();
    let verifier = PkceCodeVerifier::new(sent["code_verifier"].clone());
    assert_eq!(
        PkceCodeChallenge::from_code_verifier_sha256(&verifier).as_str(),
        query_value(&sign_in.lichess, "code_challenge")
    );
}

#[sqlx::test]
async fn a_filled_slot_keeps_its_account_when_signed_in_again(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(&pool, ALICE, team4545(), "bob").await;
    let sign_in = site.start_sign_in(TEAM4545).await;

    site.finish(&sign_in).await;

    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "team4545"), user_id("bob"))])
    );
}

#[sqlx::test]
async fn a_sign_in_is_finished_once(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(TEAM4545).await;
    site.finish(&sign_in).await;

    let again = site.finish(&sign_in).await;

    assert_eq!(again.status, StatusCode::NOT_FOUND);
    assert_eq!(site.requests_to("POST", "/api/token").await.len(), 1);
}

#[sqlx::test]
async fn coming_back_with_a_state_no_sign_in_started_asks_lichess_nothing(pool: PgPool) {
    let site = Site::new(&pool).await;
    site.start_sign_in(TEAM4545).await;
    let unknown = lichess::State::new("unknown");
    let cookie = format!("{}={}", login_cookie_name(&unknown), unknown.as_ref());

    let answer = site.come_back(unknown.as_ref(), Some(&cookie)).await;

    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(site.requests_to("POST", "/api/token").await.len(), 0);
}

#[sqlx::test]
async fn coming_back_to_a_browser_that_did_not_start_the_sign_in_links_nothing(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(TEAM4545).await;

    let answer = site.come_back(&sign_in.state, None).await;

    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(linked_accounts(&pool, ALICE).await, BTreeMap::new());
}

#[sqlx::test]
async fn a_sign_in_finishes_while_another_started_later_in_the_same_browser_is_pending(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    let first = site.start_sign_in(TEAM4545).await;
    let second = site.start_sign_in(TEAM4545).await;
    let browser = browser_keeping(&[&first.cookie, &second.cookie]);

    let finished = site.come_back(&first.state, Some(&browser)).await;

    assert_eq!(finished.status, StatusCode::OK, "{}", finished.body);
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "team4545"), user_id("alice"))])
    );
}

#[sqlx::test]
async fn a_linked_account_is_shown_linked_when_no_page_can_be_opened_to_link_back_to(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(TEAM4545).await;
    sqlx::query("DROP TABLE account_pages")
        .execute(&pool)
        .await
        .unwrap();

    let finished = site.finish(&sign_in).await;

    assert_eq!(finished.status, StatusCode::OK, "{}", finished.body);
    assert!(
        finished.body.contains("Account linked"),
        "{}",
        finished.body
    );
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "team4545"), user_id("alice"))])
    );
}

#[sqlx::test]
async fn coming_back_links_to_a_new_page_of_the_same_user(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(TEAM4545).await;

    let finished = site.finish(&sign_in).await;

    assert_eq!(page_owner(&pool, &finished.body).await, Some(alice()));
}

#[sqlx::test]
async fn a_league_that_is_not_open_cannot_be_signed_in_for(pool: PgPool) {
    let site = Site::new(&pool).await;
    let token = site.open_page().await;

    let answer = site.sign_in(&token, "source=heltour&key=lonewolf").await;

    assert_eq!(
        (answer.status, answer.location),
        (StatusCode::NOT_FOUND, None)
    );
}

#[sqlx::test]
async fn an_account_for_a_league_no_longer_open_can_be_unlinked(pool: PgPool) {
    let site = Site::new(&pool).await;
    set_rule(&pool, &league("heltour", "lonewolf"), UNLINKING_ALLOWED).await;
    link(
        &pool,
        ALICE,
        named_league("heltour", "lonewolf", "Lone Wolf"),
        "alice",
    )
    .await;
    let token = site.open_page().await;

    let answer = site.unlink(&token, "source=heltour&key=lonewolf").await;

    assert_eq!(
        (answer.status, answer.location),
        (
            StatusCode::SEE_OTHER,
            Some(public_url().join(&format!("accounts/{token}")))
        )
    );
    assert_eq!(linked_accounts(&pool, ALICE).await, BTreeMap::new());
}

#[sqlx::test]
async fn neither_an_expired_page_nor_another_users_page_unlinks_an_account(pool: PgPool) {
    let site = Site::new(&pool).await;
    set_rule(&pool, &league("heltour", "team4545"), UNLINKING_ALLOWED).await;
    link(&pool, ALICE, team4545(), "alice").await;
    let expired = Site {
        lifetime: Duration::ZERO,
        ..Site::new(&pool).await
    }
    .open_page()
    .await;
    let bobs = site.open_page_of(&chat_user(BOB, "Bob")).await;

    let unlinked_expired = site.unlink(&expired, TEAM4545).await;
    site.unlink(&bobs, TEAM4545).await;

    assert_eq!(unlinked_expired.status, StatusCode::NOT_FOUND);
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "team4545"), user_id("alice"))])
    );
}

fn use_form(token: &PageToken, key: &str, account: &str) -> String {
    format!(
        r#"<form method="post" action="{token}/use"><input type="hidden" name="source" value="heltour"><input type="hidden" name="key" value="{key}"><input type="hidden" name="account" value="{account}"><button class="btn" data-variant="primary" type="submit">Use {account}</button></form>"#
    )
}

#[sqlx::test]
async fn an_empty_separate_league_offers_each_account_its_user_has_linked_once(pool: PgPool) {
    let site = Site::new(&pool).await;
    set_rule(&pool, &league("heltour", "team4545"), SEPARATE).await;
    set_rule(&pool, &league("heltour", "lonewolf"), SEPARATE).await;
    link(
        &pool,
        ALICE,
        named_league("spreadsheet", "summer", "Summer Swiss"),
        "alice",
    )
    .await;
    link(
        &pool,
        ALICE,
        named_league("spreadsheet", "winter", "Winter Swiss"),
        "alice",
    )
    .await;
    link(
        &pool,
        ALICE,
        named_league("heltour", "lonewolf", "Lone Wolf"),
        "alicealt",
    )
    .await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert_eq!(body.matches("/use\"").count(), 2, "{body}");
    assert!(
        body.contains(
            r#"<button class="btn" data-variant="outline" type="submit">Sign in with another Lichess account</button>"#
        ),
        "{body}"
    );
    assert!(
        body.contains(&use_form(&token, "team4545", "alice")),
        "{body}"
    );
    assert!(
        body.contains(&use_form(&token, "team4545", "alicealt")),
        "{body}"
    );
}

#[sqlx::test]
async fn a_user_with_no_linked_account_is_offered_none_to_use(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(
        &pool,
        BOB,
        named_league("spreadsheet", "summer", "Summer Swiss"),
        "bob",
    )
    .await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert!(!body.contains("/use\""), "{body}");
    assert!(
        body.contains(r#"<button class="btn" data-variant="primary" type="submit">Sign in with Lichess</button>"#),
        "{body}"
    );
}

#[sqlx::test]
async fn using_an_account_already_linked_links_it_to_an_open_league(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(
        &pool,
        ALICE,
        named_league("spreadsheet", "summer", "Summer Swiss"),
        "alice",
    )
    .await;
    let token = site.open_page().await;

    let answer = site
        .use_account(&token, &format!("{TEAM4545}&account=alice"))
        .await;

    assert_eq!(
        (answer.status, answer.location),
        (
            StatusCode::SEE_OTHER,
            Some(public_url().join(&format!("accounts/{token}")))
        )
    );
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([
            (league("heltour", "team4545"), user_id("alice")),
            (league("spreadsheet", "summer"), user_id("alice")),
        ])
    );
}

#[sqlx::test]
async fn an_account_linked_only_to_another_user_cannot_be_used(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(
        &pool,
        BOB,
        named_league("spreadsheet", "summer", "Summer Swiss"),
        "bob",
    )
    .await;
    let token = site.open_page().await;

    let answer = site
        .use_account(&token, &format!("{TEAM4545}&account=bob"))
        .await;

    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(linked_accounts(&pool, ALICE).await, BTreeMap::new());
}

#[sqlx::test]
async fn an_account_cannot_be_used_for_a_league_that_is_not_open(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(
        &pool,
        ALICE,
        named_league("spreadsheet", "summer", "Summer Swiss"),
        "alice",
    )
    .await;
    let token = site.open_page().await;

    let answer = site
        .use_account(&token, "source=heltour&key=lonewolf&account=alice")
        .await;

    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("spreadsheet", "summer"), user_id("alice"))])
    );
}

#[sqlx::test]
async fn a_filled_league_keeps_its_account_when_another_is_used(pool: PgPool) {
    let site = Site::new(&pool).await;
    set_rule(&pool, &league("heltour", "team4545"), SEPARATE).await;
    link(&pool, ALICE, team4545(), "bob").await;
    link(
        &pool,
        ALICE,
        named_league("spreadsheet", "summer", "Summer Swiss"),
        "alice",
    )
    .await;
    let token = site.open_page().await;

    site.use_account(&token, &format!("{TEAM4545}&account=alice"))
        .await;

    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([
            (league("heltour", "team4545"), user_id("bob")),
            (league("spreadsheet", "summer"), user_id("alice")),
        ])
    );
}

#[sqlx::test]
async fn a_linked_account_links_to_its_profile_on_the_configured_lichess_site(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(&pool, ALICE, team4545(), "alice").await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    let profile = format!(r#"<a href="{}/@/alice">alice</a>"#, site.lichess.uri());
    assert!(body.contains(&profile), "{body}");
}

#[sqlx::test]
async fn a_user_with_no_open_league_and_nothing_linked_is_told_so_instead_of_shown_a_table(
    pool: PgPool,
) {
    let site = Site {
        open_leagues: Vec::new(),
        ..Site::new(&pool).await
    };
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert!(
        body.contains("No league is open for linking right now"),
        "{body}"
    );
    assert!(!body.contains("<table"), "{body}");
}

fn sign_in_button(label: &str) -> String {
    format!(r#"type="submit">{label}</button>"#)
}

#[sqlx::test]
async fn an_empty_shared_league_offers_only_the_account_its_user_shares(pool: PgPool) {
    let site = Site::new(&pool).await;
    set_rule(&pool, &league("heltour", "blindfold"), SEPARATE).await;
    link(
        &pool,
        ALICE,
        named_league("heltour", "lonewolf", "Lone Wolf"),
        "alice",
    )
    .await;
    link(
        &pool,
        ALICE,
        named_league("heltour", "blindfold", "Blindfold"),
        "alice_blind",
    )
    .await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert_eq!(body.matches("/use\"").count(), 1, "{body}");
    assert!(
        body.contains(&use_form(&token, "team4545", "alice")),
        "{body}"
    );
    assert!(!body.contains("Sign in with"), "{body}");
}

#[sqlx::test]
async fn an_empty_shared_league_of_a_user_who_shares_no_account_offers_every_account_and_a_sign_in(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    set_rule(&pool, &league("heltour", "blindfold"), SEPARATE).await;
    link(
        &pool,
        ALICE,
        named_league("heltour", "blindfold", "Blindfold"),
        "alice_blind",
    )
    .await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert!(
        body.contains(&use_form(&token, "team4545", "alice_blind")),
        "{body}"
    );
    assert!(
        body.contains(&sign_in_button("Sign in with another Lichess account")),
        "{body}"
    );
}

#[sqlx::test]
async fn an_account_the_user_does_not_share_cannot_be_used_for_a_shared_league(pool: PgPool) {
    let site = Site::new(&pool).await;
    set_rule(&pool, &league("heltour", "blindfold"), SEPARATE).await;
    link(
        &pool,
        ALICE,
        named_league("heltour", "lonewolf", "Lone Wolf"),
        "alice",
    )
    .await;
    link(
        &pool,
        ALICE,
        named_league("heltour", "blindfold", "Blindfold"),
        "alice_blind",
    )
    .await;
    let token = site.open_page().await;

    site.use_account(&token, &format!("{TEAM4545}&account=alice_blind"))
        .await;

    assert!(
        !linked_accounts(&pool, ALICE)
            .await
            .contains_key(&league("heltour", "team4545"))
    );
}

#[sqlx::test]
async fn signing_in_with_an_account_the_user_does_not_share_is_explained_and_links_nothing(
    pool: PgPool,
) {
    let site = Site {
        lichess: lichess_signing_in("alice_alt").await,
        ..Site::new(&pool).await
    };
    link(
        &pool,
        ALICE,
        named_league("heltour", "lonewolf", "Lone Wolf"),
        "alice",
    )
    .await;
    let sign_in = site.start_sign_in(TEAM4545).await;

    let finished = site.finish(&sign_in).await;

    assert!(
        finished.body.contains(
            "Team 4545 uses the same Lichess account as your other leagues: alice. You signed in as alice_alt, so it was not linked."
        ),
        "{}",
        finished.body
    );
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "lonewolf"), user_id("alice"))])
    );
}

#[sqlx::test]
async fn a_league_with_no_rules_shows_no_unlink_and_refuses_one(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(&pool, ALICE, team4545(), "alice").await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;
    let answer = site.unlink(&token, TEAM4545).await;

    assert!(!body.contains("/unlink\""), "{body}");
    assert!(!body.contains("unlink it first"), "{body}");
    assert!(
        body.contains("This league does not allow unlinking."),
        "{body}"
    );
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    assert_eq!(
        linked_accounts(&pool, ALICE).await,
        BTreeMap::from([(league("heltour", "team4545"), user_id("alice"))])
    );
}
