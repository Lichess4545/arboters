use std::collections::BTreeSet;

use time::macros::datetime;

use super::*;
use crate::game_monitor::{FixturesStore, NewFixtures, Period, PostgresFixturesStore};
use crate::testing::{fixture, league};

async fn store_fixtures_of(pool: &PgPool, league: League, games: &[Fixture]) {
    PostgresFixturesStore::new(pool.clone())
        .store(NewFixtures {
            league,
            period: Period::default(),
            games: games.iter().cloned().collect::<BTreeSet<_>>(),
        })
        .await
        .unwrap();
}

#[sqlx::test]
async fn a_fixture_never_rechecked_has_no_resume_point(pool: PgPool) {
    store_fixtures_of(
        &pool,
        league("heltour", "team4545"),
        &[fixture("alice", "bob")],
    )
    .await;

    let resume_point = PostgresRecheckStore::new(pool)
        .resume_point(&league("heltour", "team4545"), &fixture("alice", "bob"))
        .await
        .unwrap();

    assert_eq!(resume_point, None);
}

#[sqlx::test]
async fn the_latest_resume_point_of_each_league_and_pair_is_kept(pool: PgPool) {
    let games = [fixture("alice", "bob"), fixture("carol", "dave")];
    store_fixtures_of(&pool, league("heltour", "team4545"), &games).await;
    store_fixtures_of(&pool, league("heltour", "lonewolf"), &games).await;
    let rechecks = PostgresRecheckStore::new(pool);
    let team4545 = league("heltour", "team4545");
    let lonewolf = league("heltour", "lonewolf");
    for (league, fixture, resume_from) in [
        (
            &team4545,
            fixture("alice", "bob"),
            datetime!(2026-11-03 09:00 UTC),
        ),
        (
            &team4545,
            fixture("alice", "bob"),
            datetime!(2026-11-03 09:15 UTC),
        ),
        (
            &team4545,
            fixture("carol", "dave"),
            datetime!(2026-11-03 09:01 UTC),
        ),
        (
            &lonewolf,
            fixture("alice", "bob"),
            datetime!(2026-11-03 09:02 UTC),
        ),
    ] {
        rechecks
            .set_resume_point(league, &fixture, resume_from)
            .await
            .unwrap();
    }

    let resume_points = [
        (&team4545, fixture("alice", "bob")),
        (&team4545, fixture("carol", "dave")),
        (&lonewolf, fixture("alice", "bob")),
        (&lonewolf, fixture("carol", "dave")),
    ]
    .map(|(league, fixture)| {
        let rechecks = rechecks.clone();
        async move { rechecks.resume_point(league, &fixture).await.unwrap() }
    });

    assert_eq!(
        futures::future::join_all(resume_points).await,
        [
            Some(datetime!(2026-11-03 09:15 UTC)),
            Some(datetime!(2026-11-03 09:01 UTC)),
            Some(datetime!(2026-11-03 09:02 UTC)),
            None,
        ]
    );
}
