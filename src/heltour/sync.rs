mod config;

use std::collections::BTreeSet;
use std::time::Duration;

use kameo::actor::Recipient;
use time::OffsetDateTime;
use tokio::sync::{oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior};

use crate::game_monitor::{Fixture, NewFixtures, Period, SubmitFixtures};
use crate::telemetry::cause_of;

use super::league::MONITORED_SOURCE;
use super::pairing::{Pairing, Round};
use super::{ActiveLeagues, Heltour, League, ReadError, metrics};

pub use config::Config;

#[derive(Debug)]
struct MonitorStopped;

pub async fn keep_in_sync(
    heltour: Heltour,
    monitor: Recipient<SubmitFixtures>,
    active_leagues: watch::Sender<ActiveLeagues>,
    refresh_interval: Duration,
) {
    let mut refreshes = tokio::time::interval(refresh_interval);
    refreshes.set_missed_tick_behavior(MissedTickBehavior::Skip);
    loop {
        refreshes.tick().await;
        if refresh(&heltour, &monitor, &active_leagues, refresh_interval)
            .await
            .is_err()
        {
            tracing::info!("game monitor has stopped; ending heltour sync");
            return;
        }
    }
}

async fn refresh(
    heltour: &Heltour,
    monitor: &Recipient<SubmitFixtures>,
    active_leagues: &watch::Sender<ActiveLeagues>,
    timeout: Duration,
) -> Result<(), MonitorStopped> {
    let started = Instant::now();
    let leagues = match heltour.active_leagues(timeout).await {
        Ok(leagues) => leagues,
        Err(error) => {
            metrics::sync_failed(started.elapsed());
            tracing::warn!(error = %error, error.cause = cause_of(&error), "keeping the previous leagues and fixtures");
            return Ok(());
        }
    };
    tracing::debug!(leagues = leagues.leagues.len(), "read the active leagues");
    metrics::leagues_active(leagues.leagues.len());
    let current = leagues.leagues.clone();
    active_leagues.send_replace(leagues);
    for league in &current {
        refresh_fixtures_of(heltour, monitor, league, timeout).await?;
    }
    metrics::synced(started.elapsed());
    Ok(())
}

async fn refresh_fixtures_of(
    heltour: &Heltour,
    monitor: &Recipient<SubmitFixtures>,
    league: &League,
    timeout: Duration,
) -> Result<(), MonitorStopped> {
    match current_fixtures(heltour, league, timeout).await {
        Ok(Some(fixtures)) => {
            metrics::fixtures_submitted(&league.tag);
            submit(monitor, fixtures).await
        }
        Ok(None) => {
            metrics::no_current_round(&league.tag);
            tracing::debug!(league_source = MONITORED_SOURCE, league_key = %league.tag, "no current round");
            Ok(())
        }
        Err(error) => {
            metrics::fixtures_unread(&league.tag);
            tracing::warn!(error = %error, error.cause = cause_of(&error), league_source = MONITORED_SOURCE, league_key = %league.tag, "keeping the previous fixtures");
            Ok(())
        }
    }
}

async fn current_fixtures(
    heltour: &Heltour,
    league: &League,
    timeout: Duration,
) -> Result<Option<NewFixtures>, ReadError> {
    let rounds = heltour
        .current_rounds(&league.tag, OffsetDateTime::now_utc(), timeout)
        .await?;
    if rounds.is_empty() {
        return Ok(None);
    }
    let period = period_of(rounds.iter().map(|current| current.round));
    let games = rounds
        .into_iter()
        .flat_map(|current| current.pairings)
        .map(|pairing| fixture_of(pairing, league))
        .collect::<BTreeSet<_>>();
    Ok(Some(NewFixtures {
        league: league.tag.monitored(),
        period,
        games,
    }))
}

fn fixture_of(pairing: Pairing, league: &League) -> Fixture {
    Fixture {
        white: pairing.white,
        black: pairing.black,
        time_control: league.time_control,
        variant: league.variant,
        rated: league.rated,
    }
}

fn period_of(rounds: impl Iterator<Item = Round> + Clone) -> Period {
    Period {
        starts: earliest(rounds.clone().map(|round| round.starts)),
        ends: latest(rounds.map(|round| round.ends)),
    }
}

fn earliest(times: impl Iterator<Item = Option<OffsetDateTime>>) -> Option<OffsetDateTime> {
    times.collect::<Option<Vec<_>>>()?.into_iter().min()
}

fn latest(times: impl Iterator<Item = Option<OffsetDateTime>>) -> Option<OffsetDateTime> {
    times.collect::<Option<Vec<_>>>()?.into_iter().max()
}

async fn submit(
    monitor: &Recipient<SubmitFixtures>,
    fixtures: NewFixtures,
) -> Result<(), MonitorStopped> {
    let league = fixtures.league.clone();
    let (stored, id) = oneshot::channel();
    monitor
        .tell(SubmitFixtures { fixtures, stored })
        .await
        .map_err(|_| MonitorStopped)?;
    if let Ok(id) = id.await {
        tracing::debug!(league_source = %league.source, league_key = %league.key, fixtures_id = %id, "fixtures submitted");
    } else {
        tracing::warn!(league_source = %league.source, league_key = %league.key, "the game monitor did not store the fixtures");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
