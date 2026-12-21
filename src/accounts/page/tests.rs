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
use crate::accounts::{
    Holding, LinkingStep, NamedLeague, PostgresAccounts, Row, Rule, Sharing, Unlinking,
};
use crate::chat::ChatUserId;
use crate::game_monitor::{http_client, http_client_without_redirects};
use crate::testing::{
    Collected, LeagueSite, accounts_config, chat_user, link, named_league, page_owner, public_url,
    rows, set_rule, shared_account, user_id,
};

const ALICE: ChatUserId = ChatUserId(23);

fn alice() -> ChatUser {
    chat_user(ALICE, "Alice")
}
const LIFETIME: Duration = Duration::from_mins(15);
const SHARED: &str = "slot=shared";
const BLINDFOLD: &str = "slot=separate&source=heltour&key=blindfold";
const SEPARATE: Rule = Rule::Accounts(Sharing::Separate);
const UNLINKING_ALLOWED: Rule = Rule::Unlinking(Unlinking::Allowed);

fn team4545() -> NamedLeague {
    named_league("heltour", "team4545", "Team 4545")
}

fn lonewolf() -> NamedLeague {
    named_league("heltour", "lonewolf", "Lone Wolf")
}

fn blindfold() -> NamedLeague {
    named_league("heltour", "blindfold", "Blindfold")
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
    chat_accounts: LeagueSite,
    progress: Collected<LinkingProgress>,
}

impl Site {
    async fn new(pool: &PgPool) -> Self {
        Self {
            pool: pool.clone(),
            lichess: lichess_signing_in("alice").await,
            lifetime: LIFETIME,
            open_leagues: vec![team4545(), lonewolf(), blindfold()],
            chat_accounts: LeagueSite::Empty,
            progress: Collected::start(),
        }
    }

    fn router(&self) -> Router {
        let lichess = lichess::Api::new(
            http_client().unwrap(),
            http_client_without_redirects().unwrap(),
            &Url::parse(&self.lichess.uri()).unwrap(),
            None,
        );
        let accounts = PostgresAccounts::new(self.pool.clone());
        Pages::new(
            accounts.clone(),
            Linking::new(accounts, self.chat_accounts),
            lichess,
            &accounts_config(self.lifetime),
            OpenLeagues::new({
                let open_leagues = self.open_leagues.clone();
                move || open_leagues.clone()
            }),
            self.progress.recipient(),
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

async fn blindfold_separate(pool: &PgPool) {
    set_rule(pool, &blindfold().league, SEPARATE).await;
}

async fn linked_in_blindfold(pool: &PgPool) -> bool {
    rows(pool, ALICE, &[blindfold()]).await.iter().any(|row| {
        matches!(
            row,
            Row::Separate {
                holding: Holding::Linked { .. },
                ..
            }
        )
    })
}

fn page_url(token: &PageToken) -> Url {
    public_url().join(&format!("accounts/{token}"))
}

#[sqlx::test]
async fn a_page_shows_the_shared_account_with_its_leagues_and_each_separate_league_with_what_it_offers(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    blindfold_separate(&pool).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &site.open_leagues).await;
    let token = site.open_page().await;

    let page = site.get(&format!("/accounts/{token}")).await;

    let body = page.body;
    assert_eq!(page.status, StatusCode::OK);
    for shown in [
        "<h1>Lichess accounts of Alice</h1>".to_owned(),
        "One Lichess account is shared by every league, except those listed as allowing a separate account.</p>".to_owned(),
        r#"<td><div>Team 4545, Lone Wolf</div><div class="rule">Shared account</div></td>"#.to_owned(),
        format!(r#"<td><a href="{}/@/alice">alice</a><div class="league-site">Linked on the league site</div></td>"#, site.lichess.uri()),
        r#"<span class="unlinking-forbidden">Not every league sharing it allows unlinking.</span>"#.to_owned(),
        r#"<td><div>Blindfold</div><div class="rule">Allows a separate account</div></td><td class="not-linked">Not linked</td>"#.to_owned(),
        format!(r#"<form method="post" action="{token}/use"><input type="hidden" name="slot" value="separate"><input type="hidden" name="source" value="heltour"><input type="hidden" name="key" value="blindfold"><input type="hidden" name="account" value="alice"><button class="btn" data-variant="primary" type="submit">Use alice</button></form>"#),
        r#"<form method="post"><input type="hidden" name="slot" value="separate"><input type="hidden" name="source" value="heltour"><input type="hidden" name="key" value="blindfold"><button class="btn" data-variant="outline" type="submit">Sign in with another Lichess account</button></form>"#.to_owned(),
    ] {
        assert!(body.contains(&shown), "{shown} not in {body}");
    }
}

#[sqlx::test]
async fn an_empty_shared_account_offers_a_sign_in(pool: PgPool) {
    let site = Site::new(&pool).await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert!(
        body.contains(r#"<td class="not-linked">Not linked</td><td><div class="actions"><form method="post"><input type="hidden" name="slot" value="shared"><button class="btn" data-variant="primary" type="submit">Sign in with Lichess</button></form></div></td>"#),
        "{body}"
    );
}

#[sqlx::test]
async fn an_account_that_may_be_unlinked_offers_an_unlink_and_one_that_may_not_says_so(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    blindfold_separate(&pool).await;
    for league in [team4545(), lonewolf()] {
        set_rule(&pool, &league.league, UNLINKING_ALLOWED).await;
    }
    link(&pool, ALICE, &Slot::Shared, "alice", &site.open_leagues).await;
    link(
        &pool,
        ALICE,
        &Slot::Separate(blindfold().league),
        "alice_blind",
        &site.open_leagues,
    )
    .await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert!(
        body.contains(&format!(r#"<form method="post" action="{token}/unlink"><input type="hidden" name="slot" value="shared"><button class="btn" data-variant="outline" type="submit">Unlink</button></form>"#)),
        "{body}"
    );
    assert!(
        body.contains(
            r#"<span class="unlinking-forbidden">This league does not allow unlinking.</span>"#
        ),
        "{body}"
    );
    assert!(
        body.contains("To change an account, unlink it first."),
        "{body}"
    );
}

#[sqlx::test]
async fn a_token_that_opens_no_page_is_not_found_and_changes_nothing(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &site.open_leagues).await;
    let expired = Site {
        lifetime: Duration::ZERO,
        ..Site::new(&pool).await
    }
    .open_page()
    .await;

    for token in [expired, PageToken::generate()] {
        let answers = [
            site.get(&format!("/accounts/{token}")).await,
            site.sign_in(&token, SHARED).await,
            site.unlink(&token, SHARED).await,
            site.use_account(&token, &format!("{BLINDFOLD}&account=alice"))
                .await,
        ];
        for answer in answers {
            assert_eq!(
                (answer.status, answer.location),
                (StatusCode::NOT_FOUND, None)
            );
        }
    }
    assert_eq!(shared_account(&pool, ALICE).await, Some(user_id("alice")));
}

#[sqlx::test]
async fn signing_in_for_the_shared_account_links_the_account_lichess_names_and_revokes_its_token(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(SHARED).await;

    let finished = site.finish(&sign_in).await;

    assert_eq!(finished.status, StatusCode::OK, "{}", finished.body);
    assert!(
        finished
            .body
            .contains("Your Lichess account alice is linked to Alice."),
        "{}",
        finished.body
    );
    assert_eq!(shared_account(&pool, ALICE).await, Some(user_id("alice")));
    assert_eq!(site.requests_to("DELETE", "/api/token").await.len(), 1);
    assert_eq!(
        site.progress.all().await,
        vec![LinkingProgress {
            chat_user: ALICE,
            step: LinkingStep::LinkedSharedAccount,
        }]
    );
}

#[sqlx::test]
async fn signing_in_for_a_separate_league_links_that_league_and_reports_no_shared_link(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    blindfold_separate(&pool).await;
    let sign_in = site.start_sign_in(BLINDFOLD).await;

    site.finish(&sign_in).await;

    assert!(linked_in_blindfold(&pool).await);
    assert_eq!(shared_account(&pool, ALICE).await, None);
    assert_eq!(site.progress.all().await, Vec::new());
}

#[sqlx::test]
async fn signing_in_proves_the_login_with_the_verifier_of_the_challenge_sent_to_lichess(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(SHARED).await;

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
async fn a_sign_in_is_finished_once(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(SHARED).await;
    site.finish(&sign_in).await;

    let again = site.finish(&sign_in).await;

    assert_eq!(again.status, StatusCode::NOT_FOUND);
    assert_eq!(site.requests_to("POST", "/api/token").await.len(), 1);
}

#[sqlx::test]
async fn coming_back_with_a_state_no_sign_in_started_asks_lichess_nothing(pool: PgPool) {
    let site = Site::new(&pool).await;
    site.start_sign_in(SHARED).await;
    let unknown = lichess::State::new("unknown");
    let cookie = format!("{}={}", login_cookie_name(&unknown), unknown.as_ref());

    let answer = site.come_back(unknown.as_ref(), Some(&cookie)).await;

    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(site.requests_to("POST", "/api/token").await.len(), 0);
}

#[sqlx::test]
async fn coming_back_to_a_browser_that_did_not_start_the_sign_in_links_nothing(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(SHARED).await;

    let answer = site.come_back(&sign_in.state, None).await;

    assert_eq!(answer.status, StatusCode::NOT_FOUND);
    assert_eq!(shared_account(&pool, ALICE).await, None);
}

#[sqlx::test]
async fn a_sign_in_finishes_while_another_started_later_in_the_same_browser_is_pending(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    let first = site.start_sign_in(SHARED).await;
    let second = site.start_sign_in(SHARED).await;
    let browser = browser_keeping(&[&first.cookie, &second.cookie]);

    let finished = site.come_back(&first.state, Some(&browser)).await;

    assert_eq!(finished.status, StatusCode::OK, "{}", finished.body);
    assert_eq!(shared_account(&pool, ALICE).await, Some(user_id("alice")));
}

#[sqlx::test]
async fn a_linked_account_is_shown_linked_when_no_page_can_be_opened_to_link_back_to(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(SHARED).await;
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
}

#[sqlx::test]
async fn coming_back_links_to_a_new_page_of_the_same_user(pool: PgPool) {
    let site = Site::new(&pool).await;
    let sign_in = site.start_sign_in(SHARED).await;

    let finished = site.finish(&sign_in).await;

    assert_eq!(page_owner(&pool, &finished.body).await, Some(alice()));
}

#[sqlx::test]
async fn a_refused_sign_in_says_why(pool: PgPool) {
    let site = Site::new(&pool).await;
    link(&pool, ALICE, &Slot::Shared, "alice_alt", &site.open_leagues).await;
    let shared_again = site.start_sign_in(SHARED).await;
    let not_separate = site.start_sign_in(BLINDFOLD).await;

    let already_linked = site.finish(&shared_again).await.body;
    let not_offered = site.finish(&not_separate).await.body;

    assert!(
        already_linked.contains("You already have a shared Lichess account linked, so nothing changed. To change it, unlink it first."),
        "{already_linked}"
    );
    assert!(
        not_offered.contains("That league is no longer open for linking, so nothing changed."),
        "{not_offered}"
    );
}

#[sqlx::test]
async fn signing_in_with_an_account_someone_else_has_linked_says_so_without_naming_them(
    pool: PgPool,
) {
    let site = Site::new(&pool).await;
    link(
        &pool,
        ChatUserId(24),
        &Slot::Shared,
        "alice",
        &site.open_leagues,
    )
    .await;
    site.open_page_of(&chat_user(ChatUserId(24), "Bob")).await;
    let sign_in = site.start_sign_in(SHARED).await;

    let body = site.finish(&sign_in).await.body;

    assert!(
        body.contains(
            "That Lichess account is linked to someone else. Ask a moderator if it's yours."
        ),
        "{body}"
    );
    assert!(!body.contains("Bob"), "{body}");
}

#[sqlx::test]
async fn using_an_account_links_it_and_goes_back_to_the_page(pool: PgPool) {
    let site = Site::new(&pool).await;
    blindfold_separate(&pool).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &site.open_leagues).await;
    let token = site.open_page().await;

    let answer = site
        .use_account(&token, &format!("{BLINDFOLD}&account=alice"))
        .await;

    assert_eq!(
        (answer.status, answer.location),
        (StatusCode::SEE_OTHER, Some(page_url(&token)))
    );
    assert!(linked_in_blindfold(&pool).await);
}

#[sqlx::test]
async fn using_an_account_the_page_did_not_offer_is_not_found(pool: PgPool) {
    let site = Site::new(&pool).await;
    let token = site.open_page().await;

    let answer = site
        .use_account(&token, &format!("{SHARED}&account=bob"))
        .await;

    assert_eq!(answer.status, StatusCode::NOT_FOUND);
}

#[sqlx::test]
async fn an_unlink_goes_back_to_the_page_and_a_forbidden_one_is_refused(pool: PgPool) {
    let site = Site::new(&pool).await;
    blindfold_separate(&pool).await;
    set_rule(&pool, &blindfold().league, UNLINKING_ALLOWED).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &site.open_leagues).await;
    link(
        &pool,
        ALICE,
        &Slot::Separate(blindfold().league),
        "alice_blind",
        &site.open_leagues,
    )
    .await;
    let token = site.open_page().await;

    let forbidden = site.unlink(&token, SHARED).await;
    let unlinked = site.unlink(&token, BLINDFOLD).await;

    assert_eq!(forbidden.status, StatusCode::FORBIDDEN);
    assert_eq!(
        (unlinked.status, unlinked.location),
        (StatusCode::SEE_OTHER, Some(page_url(&token)))
    );
    assert!(!linked_in_blindfold(&pool).await);
}

async fn site_while(pool: &PgPool, chat_accounts: LeagueSite) -> Site {
    Site {
        chat_accounts,
        ..Site::new(pool).await
    }
}

async fn account_cell_while(pool: &PgPool, league_site: LeagueSite) -> (String, String) {
    let site = site_while(pool, league_site).await;
    link(pool, ALICE, &Slot::Shared, "alice", &site.open_leagues).await;
    let token = site.open_page().await;
    let body = site.get(&format!("/accounts/{token}")).await.body;
    let account = format!(r#"<td><a href="{}/@/alice">alice</a>"#, site.lichess.uri());
    (body, account)
}

#[sqlx::test]
async fn the_shared_account_shows_its_league_site_status(pool: PgPool) {
    for (league_site, status) in [
        (
            LeagueSite::Linked,
            r#"<div class="league-site">Linked on the league site</div></td>"#,
        ),
        (
            LeagueSite::LinkedToAnother,
            r#"<div class="alert" data-variant="destructive"><h2>The league site links it to someone else. Contact a moderator.</h2></div></td>"#,
        ),
        (
            LeagueSite::OldSlackAccount,
            r#"<div class="alert" data-variant="destructive"><h2>The league site still has an old Slack account for alice. Contact a moderator to update it.</h2></div></td>"#,
        ),
        (
            LeagueSite::Unreachable,
            r#"<div class="league-site">Couldn't check the league site right now.</div></td>"#,
        ),
    ] {
        let (body, account) = account_cell_while(&pool, league_site).await;

        assert!(
            body.contains(&format!("{account}{status}")),
            "{league_site:?}: {body}"
        );
    }
}

#[sqlx::test]
async fn a_separate_leagues_account_shows_no_league_site_status_even_when_it_is_the_shared_one(
    pool: PgPool,
) {
    let site = site_while(&pool, LeagueSite::Linked).await;
    blindfold_separate(&pool).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &site.open_leagues).await;
    link(
        &pool,
        ALICE,
        &Slot::Separate(blindfold().league),
        "alice",
        &site.open_leagues,
    )
    .await;
    let token = site.open_page().await;

    let body = site.get(&format!("/accounts/{token}")).await.body;

    assert_eq!(
        body.matches("Linked on the league site").count(),
        1,
        "{body}"
    );
}

#[sqlx::test]
async fn signing_in_with_an_account_the_league_site_has_for_an_old_slack_account_says_so(
    pool: PgPool,
) {
    let site = site_while(&pool, LeagueSite::OldSlackAccount).await;
    let sign_in = site.start_sign_in(SHARED).await;

    let body = site.finish(&sign_in).await.body;

    assert!(
        body.contains("The league site still has an old Slack account for alice. Contact a moderator to update it."),
        "{body}"
    );
}

#[sqlx::test]
async fn signing_in_with_an_account_the_league_site_links_to_someone_else_says_so(pool: PgPool) {
    let site = site_while(&pool, LeagueSite::LinkedToAnother).await;
    let sign_in = site.start_sign_in(SHARED).await;

    let body = site.finish(&sign_in).await.body;

    assert!(
        body.contains("The league site links alice to someone else. Contact a moderator."),
        "{body}"
    );
}

#[sqlx::test]
async fn signing_in_while_the_league_site_cannot_be_reached_asks_to_try_again_later(pool: PgPool) {
    let site = site_while(&pool, LeagueSite::Unreachable).await;
    let sign_in = site.start_sign_in(SHARED).await;

    let body = site.finish(&sign_in).await.body;

    assert!(
        body.contains(
            "We couldn't reach the league site, so nothing changed. Please try again later."
        ),
        "{body}"
    );
}
