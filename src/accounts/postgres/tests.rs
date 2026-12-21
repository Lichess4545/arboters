use std::collections::{BTreeMap, BTreeSet};

use sqlx::PgPool;
use sqlx::migrate::Migrator;

use super::*;
use crate::accounts::{Holding, Row};
use crate::testing::{
    chat_user, league, link, named_league, rows, set_rule, shared_account, user_id,
};

const ALICE: ChatUserId = ChatUserId(23);
const BOB: ChatUserId = ChatUserId(24);

fn alice() -> ChatUser {
    chat_user(ALICE, "Alice")
}

const SEPARATE: Rule = Rule::Accounts(Sharing::Separate);
const SHARED: Rule = Rule::Accounts(Sharing::Shared);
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

fn open() -> Vec<NamedLeague> {
    vec![team4545(), lonewolf(), blindfold()]
}

fn blind() -> Slot {
    Slot::Separate(blindfold().league)
}

fn names(leagues: &[NamedLeague]) -> Vec<LeagueName> {
    leagues.iter().map(|league| league.name.clone()).collect()
}

fn accounts(names: &[&str]) -> BTreeSet<lichess::UserId> {
    names.iter().map(|name| user_id(name)).collect()
}

fn linked(account: &str, unlinking: Unlinking) -> Holding {
    Holding::Linked {
        account: user_id(account),
        unlinking,
    }
}

fn empty(usable: &[&str]) -> Holding {
    Holding::Empty {
        usable: accounts(usable),
    }
}

fn unlinked_shared(account: &str) -> UnlinkOutcome {
    UnlinkOutcome::Unlinked(Link::Shared(user_id(account)))
}

fn unlinked_blindfold(account: &str) -> UnlinkOutcome {
    UnlinkOutcome::Unlinked(Link::Separate(blindfold(), user_id(account)))
}

async fn unlink(pool: &PgPool, slot: &Slot) -> UnlinkOutcome {
    PostgresAccounts::new(pool.clone())
        .unlink(ALICE, slot, &open())
        .await
        .unwrap()
}

async fn use_account(pool: &PgPool, slot: &Slot, account: &str) -> LinkOutcome {
    PostgresAccounts::new(pool.clone())
        .link(ALICE, slot, &Choice::Use(user_id(account)), &open())
        .await
        .unwrap()
}

#[sqlx::test]
async fn a_new_user_has_one_empty_shared_account_for_the_open_shared_leagues_and_a_row_per_separate_league(
    pool: PgPool,
) {
    set_rule(&pool, &blindfold().league, SEPARATE).await;

    assert_eq!(
        rows(&pool, ALICE, &open()).await,
        vec![
            Row::Shared {
                leagues: names(&[team4545(), lonewolf()]),
                holding: empty(&[]),
            },
            Row::Separate {
                league: blindfold(),
                holding: empty(&[]),
            },
        ]
    );
}

#[sqlx::test]
async fn the_shared_account_is_used_by_every_shared_league_including_those_that_open_later(
    pool: PgPool,
) {
    let linked_now = link(&pool, ALICE, &Slot::Shared, "alice", &[team4545()]).await;

    assert_eq!(
        linked_now,
        LinkOutcome::Linked(Link::Shared(user_id("alice")))
    );
    assert_eq!(
        rows(&pool, ALICE, &[team4545(), lonewolf()]).await,
        vec![Row::Shared {
            leagues: names(&[team4545(), lonewolf()]),
            holding: linked("alice", Unlinking::Forbidden),
        }]
    );
}

#[sqlx::test]
async fn a_linked_shared_account_keeps_its_account(pool: PgPool) {
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;

    let again = link(&pool, ALICE, &Slot::Shared, "alice_alt", &open()).await;

    assert_eq!(again, LinkOutcome::AlreadyLinked);
    assert_eq!(shared_account(&pool, ALICE).await, Some(user_id("alice")));
}

#[sqlx::test]
async fn another_users_shared_account_is_not_theirs(pool: PgPool) {
    link(&pool, BOB, &Slot::Shared, "bob", &open()).await;

    assert_eq!(shared_account(&pool, ALICE).await, None);
}

#[sqlx::test]
async fn a_separate_league_takes_any_account_of_its_own(pool: PgPool) {
    set_rule(&pool, &blindfold().league, SEPARATE).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;

    let blindfold_linked = link(&pool, ALICE, &blind(), "alice_blind", &open()).await;

    assert_eq!(
        blindfold_linked,
        LinkOutcome::Linked(Link::Separate(blindfold(), user_id("alice_blind")))
    );
    assert_eq!(
        rows(&pool, ALICE, &open()).await,
        vec![
            Row::Shared {
                leagues: names(&[team4545(), lonewolf()]),
                holding: linked("alice", Unlinking::Forbidden),
            },
            Row::Separate {
                league: blindfold(),
                holding: linked("alice_blind", Unlinking::Forbidden),
            },
        ]
    );
}

#[sqlx::test]
async fn only_an_open_separate_league_is_offered_its_own_account(pool: PgPool) {
    set_rule(&pool, &league("spreadsheet", "summer"), SEPARATE).await;

    let shared_league = link(
        &pool,
        ALICE,
        &Slot::Separate(team4545().league),
        "alice",
        &open(),
    )
    .await;
    let closed = link(
        &pool,
        ALICE,
        &Slot::Separate(league("spreadsheet", "summer")),
        "alice",
        &open(),
    )
    .await;

    assert_eq!(
        (shared_league, closed),
        (LinkOutcome::NotOffered, LinkOutcome::NotOffered)
    );
    assert_eq!(rows(&pool, ALICE, &open()).await.len(), 1);
}

#[sqlx::test]
async fn an_empty_slot_offers_each_account_its_user_has_and_takes_only_those(pool: PgPool) {
    set_rule(&pool, &blindfold().league, SEPARATE).await;
    set_rule(&pool, &lonewolf().league, SEPARATE).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
    link(
        &pool,
        ALICE,
        &Slot::Separate(lonewolf().league),
        "alice_alt",
        &open(),
    )
    .await;
    link(&pool, BOB, &Slot::Shared, "bob", &open()).await;

    let offered = rows(&pool, ALICE, &open()).await;
    let bobs = use_account(&pool, &blind(), "bob").await;
    let alts = use_account(&pool, &blind(), "alice_alt").await;

    assert_eq!(
        offered.last(),
        Some(&Row::Separate {
            league: blindfold(),
            holding: empty(&["alice", "alice_alt"]),
        })
    );
    assert_eq!(
        (bobs, alts),
        (
            LinkOutcome::NotOffered,
            LinkOutcome::Linked(Link::Separate(blindfold(), user_id("alice_alt")))
        )
    );
}

#[sqlx::test]
async fn the_shared_account_unlinks_only_when_every_open_shared_league_allows_it(pool: PgPool) {
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
    set_rule(&pool, &team4545().league, UNLINKING_ALLOWED).await;
    set_rule(&pool, &lonewolf().league, UNLINKING_ALLOWED).await;

    let forbidden_by_blindfold = unlink(&pool, &Slot::Shared).await;
    set_rule(&pool, &blindfold().league, UNLINKING_ALLOWED).await;
    let allowed = unlink(&pool, &Slot::Shared).await;
    let again = unlink(&pool, &Slot::Shared).await;

    assert_eq!(
        (forbidden_by_blindfold, allowed, again),
        (
            UnlinkOutcome::Forbidden,
            unlinked_shared("alice"),
            UnlinkOutcome::NotLinked
        )
    );
    assert_eq!(shared_account(&pool, ALICE).await, None);
}

#[sqlx::test]
async fn a_separate_league_unlinks_by_its_own_rule_and_leaves_the_shared_account(pool: PgPool) {
    set_rule(&pool, &blindfold().league, SEPARATE).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
    link(&pool, ALICE, &blind(), "alice_blind", &open()).await;

    let forbidden = unlink(&pool, &blind()).await;
    set_rule(&pool, &blindfold().league, UNLINKING_ALLOWED).await;
    let allowed = unlink(&pool, &blind()).await;

    assert_eq!(
        (forbidden, allowed),
        (UnlinkOutcome::Forbidden, unlinked_blindfold("alice_blind"))
    );
    assert_eq!(
        rows(&pool, ALICE, &open()).await.last(),
        Some(&Row::Separate {
            league: blindfold(),
            holding: empty(&["alice"]),
        })
    );
}

#[sqlx::test]
async fn a_separate_league_no_longer_open_keeps_its_row_by_the_name_it_was_linked_with(
    pool: PgPool,
) {
    set_rule(&pool, &blindfold().league, SEPARATE).await;
    set_rule(&pool, &blindfold().league, UNLINKING_ALLOWED).await;
    link(&pool, ALICE, &blind(), "alice_blind", &open()).await;

    let closed = rows(&pool, ALICE, &[]).await;
    let unlinked = PostgresAccounts::new(pool.clone())
        .unlink(ALICE, &blind(), &[])
        .await
        .unwrap();

    assert_eq!(
        closed.last(),
        Some(&Row::Separate {
            league: blindfold(),
            holding: linked("alice_blind", Unlinking::Allowed),
        })
    );
    assert_eq!(unlinked, unlinked_blindfold("alice_blind"));
}

#[sqlx::test]
async fn a_league_made_shared_plays_with_the_shared_account(pool: PgPool) {
    set_rule(&pool, &blindfold().league, SEPARATE).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
    link(&pool, ALICE, &blind(), "alice_blind", &open()).await;

    set_rule(&pool, &blindfold().league, SHARED).await;

    assert_eq!(
        rows(&pool, ALICE, &open()).await,
        vec![Row::Shared {
            leagues: names(&open()),
            holding: linked("alice", Unlinking::Forbidden),
        }]
    );
}

#[sqlx::test]
async fn shared_accounts_linked_at_the_same_time_link_only_one(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool.clone());

    for user in 1..=20 {
        let (main, alt) = (
            Choice::SignedInAs(user_id(&format!("player{user}"))),
            Choice::SignedInAs(user_id(&format!("player{user}_alt"))),
        );
        let (first, second) = tokio::join!(
            accounts.link(ChatUserId(user), &Slot::Shared, &main, &[]),
            accounts.link(ChatUserId(user), &Slot::Shared, &alt, &[]),
        );

        let outcomes = [first.unwrap(), second.unwrap()];
        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| **outcome == LinkOutcome::AlreadyLinked)
                .count(),
            1,
            "user {user}: {outcomes:?}"
        );
    }
}

#[sqlx::test]
async fn an_account_one_user_has_linked_links_nowhere_for_anyone_else(pool: PgPool) {
    set_rule(&pool, &blindfold().league, SEPARATE).await;
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;

    let shared = link(&pool, BOB, &Slot::Shared, "alice", &open()).await;
    let separate = link(&pool, BOB, &blind(), "alice", &open()).await;

    assert_eq!(
        (shared, separate),
        (LinkOutcome::OwnedByAnother, LinkOutcome::OwnedByAnother)
    );
    assert_eq!(shared_account(&pool, BOB).await, None);
}

#[sqlx::test]
async fn an_account_is_freed_once_its_user_has_unlinked_it_everywhere(pool: PgPool) {
    set_rule(&pool, &blindfold().league, SEPARATE).await;
    for league in open() {
        set_rule(&pool, &league.league, UNLINKING_ALLOWED).await;
    }
    link(&pool, ALICE, &Slot::Shared, "alice", &open()).await;
    use_account(&pool, &blind(), "alice").await;

    unlink(&pool, &Slot::Shared).await;
    let still_used = link(&pool, BOB, &Slot::Shared, "alice", &open()).await;
    unlink(&pool, &blind()).await;
    let bobs = link(&pool, BOB, &Slot::Shared, "alice", &open()).await;

    assert_eq!(
        (still_used, bobs),
        (
            LinkOutcome::OwnedByAnother,
            LinkOutcome::Linked(Link::Shared(user_id("alice")))
        )
    );
}

#[sqlx::test]
async fn an_account_two_users_link_at_the_same_time_is_linked_once(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool.clone());

    for player in 1..=20 {
        let account = Choice::SignedInAs(user_id(&format!("player{player}")));
        let (first, second) = tokio::join!(
            accounts.link(ChatUserId(player), &Slot::Shared, &account, &[]),
            accounts.link(ChatUserId(player + 100), &Slot::Shared, &account, &[]),
        );

        let outcomes = [first.unwrap(), second.unwrap()];
        assert_eq!(
            outcomes
                .iter()
                .filter(|outcome| **outcome == LinkOutcome::OwnedByAnother)
                .count(),
            1,
            "player{player}: {outcomes:?}"
        );
    }
}

static MIGRATOR: Migrator = sqlx::migrate!();
const BEFORE_SHARED_ACCOUNTS: i64 = 20_261_122_000_002;
const SHARED_ACCOUNTS: i64 = 20_261_122_000_003;
const BEFORE_OWNERS: i64 = 20_261_122_000_004;
const OWNERS: i64 = 20_261_122_000_005;

async fn link_before_shared_accounts(pool: &PgPool, chat_user: i64, key: &str, account: &str) {
    sqlx::query("INSERT INTO league_accounts VALUES ($1, 'heltour', $2, $2, $3)")
        .bind(chat_user)
        .bind(key)
        .bind(account)
        .execute(pool)
        .await
        .unwrap();
}

async fn separate_before_shared_accounts(pool: &PgPool, key: &str) {
    sqlx::query("INSERT INTO league_account_rules VALUES ('heltour', $1, 'separate', 'forbidden')")
        .bind(key)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn migrating_moves_the_links_of_shared_leagues_to_the_shared_account(pool: PgPool) {
    MIGRATOR
        .run_to(BEFORE_SHARED_ACCOUNTS, &pool)
        .await
        .unwrap();
    separate_before_shared_accounts(&pool, "blindfold").await;
    link_before_shared_accounts(&pool, 23, "team4545", "alice").await;
    link_before_shared_accounts(&pool, 23, "lonewolf", "alice").await;
    link_before_shared_accounts(&pool, 23, "blindfold", "alice_blind").await;

    MIGRATOR.run(&pool).await.unwrap();

    assert_eq!(
        rows(&pool, ALICE, &[]).await,
        vec![
            Row::Shared {
                leagues: Vec::new(),
                holding: linked("alice", Unlinking::Allowed),
            },
            Row::Separate {
                league: named_league("heltour", "blindfold", "blindfold"),
                holding: linked("alice_blind", Unlinking::Forbidden),
            },
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn migrating_fails_naming_each_user_with_several_accounts_in_shared_leagues(pool: PgPool) {
    MIGRATOR
        .run_to(BEFORE_SHARED_ACCOUNTS, &pool)
        .await
        .unwrap();
    separate_before_shared_accounts(&pool, "blindfold").await;
    link_before_shared_accounts(&pool, 23, "team4545", "alice").await;
    link_before_shared_accounts(&pool, 23, "lonewolf", "alice_alt").await;
    link_before_shared_accounts(&pool, 24, "team4545", "bob").await;
    link_before_shared_accounts(&pool, 24, "blindfold", "bob_blind").await;

    let failed = MIGRATOR.run_to(SHARED_ACCOUNTS, &pool).await.unwrap_err();

    assert!(
        failed
            .to_string()
            .contains("chat users with more than one Lichess account in shared leagues: chat user 23 (alice, alice_alt)"),
        "{failed}"
    );
    let links: i64 = sqlx::query_scalar("SELECT count(*) FROM league_accounts")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(links, 4);
}

async fn share_before_owners(pool: &PgPool, chat_user: i64, account: &str) {
    sqlx::query("INSERT INTO shared_accounts VALUES ($1, $2)")
        .bind(chat_user)
        .bind(account)
        .execute(pool)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn migrating_makes_each_linked_account_its_users_own(pool: PgPool) {
    MIGRATOR.run_to(BEFORE_OWNERS, &pool).await.unwrap();
    share_before_owners(&pool, 23, "alice").await;

    MIGRATOR.run(&pool).await.unwrap();

    assert_eq!(
        link(&pool, BOB, &Slot::Shared, "alice", &[]).await,
        LinkOutcome::OwnedByAnother
    );
}

#[sqlx::test(migrations = false)]
async fn migrating_fails_naming_each_lichess_account_linked_by_several_users(pool: PgPool) {
    MIGRATOR.run_to(BEFORE_OWNERS, &pool).await.unwrap();
    share_before_owners(&pool, 23, "alice").await;
    share_before_owners(&pool, 25, "carol").await;
    link_before_shared_accounts(&pool, 24, "blindfold", "alice").await;

    let failed = MIGRATOR.run_to(OWNERS, &pool).await.unwrap_err();

    assert!(
        failed.to_string().contains(
            "Lichess accounts linked by more than one chat user: alice (chat users 23, 24)"
        ),
        "{failed}"
    );
}

#[sqlx::test(migrations = false)]
async fn every_migration_reverts(pool: PgPool) {
    MIGRATOR.run(&pool).await.unwrap();

    MIGRATOR.undo(&pool, 0).await.unwrap();
}

#[sqlx::test]
async fn a_page_belongs_to_the_user_it_was_opened_for_by_their_name(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let token = PageToken::generate();

    accounts
        .open_page(&alice(), &token, Duration::from_mins(15))
        .await
        .unwrap();

    assert_eq!(accounts.page_owner(&token).await.unwrap(), Some(alice()));
}

#[sqlx::test]
async fn an_expired_page_belongs_to_nobody(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let token = PageToken::generate();

    accounts
        .open_page(&alice(), &token, Duration::ZERO)
        .await
        .unwrap();

    assert_eq!(accounts.page_owner(&token).await.unwrap(), None);
}

#[sqlx::test]
async fn a_token_no_page_was_opened_with_belongs_to_nobody(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    accounts
        .open_page(&alice(), &PageToken::generate(), Duration::from_mins(15))
        .await
        .unwrap();

    assert_eq!(
        accounts.page_owner(&PageToken::generate()).await.unwrap(),
        None
    );
}

#[sqlx::test]
async fn opening_a_page_removes_the_expired_ones(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool.clone());
    accounts
        .open_page(&alice(), &PageToken::generate(), Duration::ZERO)
        .await
        .unwrap();
    let live = PageToken::generate();

    accounts
        .open_page(&alice(), &live, Duration::from_mins(15))
        .await
        .unwrap();

    let pages: i64 = sqlx::query_scalar("SELECT count(*) FROM account_pages")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pages, 1);
    assert_eq!(accounts.page_owner(&live).await.unwrap(), Some(alice()));
}

#[sqlx::test]
async fn a_login_is_taken_once(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let state = lichess::State::new("s1");
    let login = Login {
        chat_user: alice(),
        slot: Slot::Separate(league("heltour", "team4545")),
        verifier: lichess::CodeVerifier::new("v1"),
    };
    accounts
        .start_login(&state, &login, Duration::from_mins(15))
        .await
        .unwrap();

    let first = accounts.take_login(&state).await.unwrap();
    let second = accounts.take_login(&state).await.unwrap();

    assert_eq!((first, second), (Some(login), None));
}

#[sqlx::test]
async fn an_expired_login_is_not_taken(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let state = lichess::State::new("s1");
    let login = Login {
        chat_user: alice(),
        slot: Slot::Separate(league("heltour", "team4545")),
        verifier: lichess::CodeVerifier::new("v1"),
    };
    accounts
        .start_login(&state, &login, Duration::ZERO)
        .await
        .unwrap();

    assert_eq!(accounts.take_login(&state).await.unwrap(), None);
}

#[sqlx::test]
async fn starting_a_login_removes_the_expired_ones(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool.clone());
    let login = Login {
        chat_user: alice(),
        slot: Slot::Shared,
        verifier: lichess::CodeVerifier::new("v1"),
    };
    accounts
        .start_login(&lichess::State::new("s1"), &login, Duration::ZERO)
        .await
        .unwrap();
    let live = lichess::State::new("s2");

    accounts
        .start_login(&live, &login, Duration::from_mins(15))
        .await
        .unwrap();

    let logins: i64 = sqlx::query_scalar("SELECT count(*) FROM lichess_logins")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(logins, 1);
    assert_eq!(accounts.take_login(&live).await.unwrap(), Some(login));
}

#[sqlx::test]
async fn setting_a_rule_keeps_the_leagues_other_rule(pool: PgPool) {
    let accounts = PostgresAccounts::new(pool);
    let team4545 = league("heltour", "team4545");

    let separate = accounts.set_rule(&team4545, SEPARATE).await.unwrap();
    let allowed = accounts
        .set_rule(&team4545, Rule::Unlinking(Unlinking::Allowed))
        .await
        .unwrap();

    let both = Rules {
        accounts: Sharing::Separate,
        unlinking: Unlinking::Allowed,
    };
    assert_eq!(
        separate,
        Rules {
            accounts: Sharing::Separate,
            unlinking: Unlinking::Forbidden,
        }
    );
    assert_eq!(allowed, both);
    assert_eq!(
        accounts.rules().await.unwrap(),
        LeagueRules(BTreeMap::from([(team4545, both)]))
    );
}
