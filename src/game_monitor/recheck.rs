mod config;
mod pace;

use std::collections::VecDeque;
use std::convert::Infallible;
use std::time::Duration;

use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::message::{Context, Message, StreamMessage};
use time::OffsetDateTime;
use tokio::sync::watch;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_stream::wrappers::IntervalStream;

use crate::lichess::{self, GameState, GamesUserError, GamesUserQuery};
use crate::telemetry::{actor_name, cause_of};

use super::fixtures::{Fixture, Fixtures};
use super::{League, RecheckStore, metrics};

pub use config::Config;
use pace::Pace;

const RESUME_OVERLAP: Duration = Duration::from_mins(1);

#[derive(Debug)]
pub struct Rechecker<S> {
    lichess: lichess::Api,
    store: S,
    active_fixtures: watch::Receiver<Vec<Fixtures>>,
    games: Recipient<GameState>,
    config: Config,
    pace: Pace,
    due: VecDeque<Due>,
    next_pass: Instant,
}

#[derive(Clone, Debug)]
struct Due {
    league: League,
    fixture: Fixture,
    played_since: OffsetDateTime,
}

impl Due {
    fn all_of(fixtures: &Fixtures) -> impl Iterator<Item = Self> + '_ {
        fixtures.games.iter().map(|fixture| Self {
            league: fixtures.league.clone(),
            fixture: fixture.clone(),
            played_since: fixtures.played_since(),
        })
    }

    fn since(&self, resume_point: Option<OffsetDateTime>) -> OffsetDateTime {
        resume_point.map_or(self.played_since, |resume_from| {
            resume_from.max(self.played_since)
        })
    }

    fn query(&self, since: OffsetDateTime) -> GamesUserQuery {
        GamesUserQuery {
            vs: self.fixture.black.clone(),
            since,
        }
    }
}

impl<S: RecheckStore> Rechecker<S> {
    #[must_use]
    pub fn new(
        lichess: lichess::Api,
        store: S,
        active_fixtures: watch::Receiver<Vec<Fixtures>>,
        games: Recipient<GameState>,
        config: Config,
    ) -> Self {
        Self {
            lichess,
            store,
            active_fixtures,
            games,
            config,
            pace: Pace::new(&config),
            due: VecDeque::new(),
            next_pass: Instant::now(),
        }
    }

    async fn take_turn(&mut self) {
        if !self.pace.allows_a_request() {
            return;
        }
        if let Some(due) = self.next_due() {
            self.recheck(&due).await;
        }
    }

    fn next_due(&mut self) -> Option<Due> {
        if self.due.is_empty() && Instant::now() >= self.next_pass {
            self.start_pass();
        }
        self.due.pop_front()
    }

    fn start_pass(&mut self) {
        self.next_pass = Instant::now() + self.config.interval;
        self.due = self
            .active_fixtures
            .borrow()
            .iter()
            .flat_map(Due::all_of)
            .collect();
    }

    async fn recheck(&mut self, due: &Due) {
        let Some(since) = self.since(due).await else {
            return;
        };
        let asked_at = OffsetDateTime::now_utc();
        let answer = self
            .lichess
            .games_user(&due.fixture.white, &due.query(since), self.config.interval)
            .await;
        match answer {
            Ok(games) => {
                metrics::rechecked();
                self.pace.space_out();
                tracing::debug!(white = %due.fixture.white, black = %due.fixture.black, games = games.len(), "finished games rechecked");
                let resume_from = resume_point(asked_at, &games);
                self.hand_over_ended(games).await;
                self.remember(due, resume_from).await;
            }
            Err(GamesUserError::RateLimited) => {
                metrics::recheck_rate_limited();
                self.pace.back_off();
                tracing::warn!(retry_in_seconds = self.config.rate_limit_backoff.as_secs_f64(), white = %due.fixture.white, black = %due.fixture.black, "rate limited by lichess while rechecking finished games");
            }
            Err(error) => {
                metrics::recheck_failed();
                self.pace.space_out();
                log_failure(due, &error);
            }
        }
    }

    async fn since(&self, due: &Due) -> Option<OffsetDateTime> {
        match self.store.resume_point(&due.league, &due.fixture).await {
            Ok(resume_point) => Some(due.since(resume_point)),
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), league_source = %due.league.source, league_key = %due.league.key, white = %due.fixture.white, black = %due.fixture.black, "could not read where the recheck resumes");
                None
            }
        }
    }

    async fn hand_over_ended(&self, games: Vec<GameState>) {
        for game in games.into_iter().filter(|game| game.status.has_ended()) {
            if let Err(error) = self.games.tell(game).await {
                tracing::warn!(error = %error, error.cause = cause_of(&error), "could not hand a rechecked game to the game monitor");
            }
        }
    }

    async fn remember(&self, due: &Due, resume_from: OffsetDateTime) {
        if let Err(error) = self
            .store
            .set_resume_point(&due.league, &due.fixture, resume_from)
            .await
        {
            tracing::error!(error = %error, error.cause = cause_of(&error), league_source = %due.league.source, league_key = %due.league.key, white = %due.fixture.white, black = %due.fixture.black, "could not record where the recheck resumes");
        }
    }
}

fn resume_point(asked_at: OffsetDateTime, games: &[GameState]) -> OffsetDateTime {
    games
        .iter()
        .filter(|game| !game.status.has_ended())
        .filter_map(|game| game.game.created_at)
        .fold(asked_at - RESUME_OVERLAP, OffsetDateTime::min)
}

fn log_failure(due: &Due, error: &GamesUserError) {
    if matches!(error, GamesUserError::Undecodable { .. }) {
        tracing::error!(error = %error, error.cause = cause_of(error), white = %due.fixture.white, black = %due.fixture.black, "could not read the finished games");
    } else {
        tracing::warn!(error = %error, error.cause = cause_of(error), white = %due.fixture.white, black = %due.fixture.black, "could not recheck finished games");
    }
}

impl<S: RecheckStore> Actor for Rechecker<S> {
    type Args = Self;
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        rechecker: Self,
        rechecker_ref: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        let mut turns = tokio::time::interval(rechecker.config.request_interval);
        turns.set_missed_tick_behavior(MissedTickBehavior::Skip);
        rechecker_ref.attach_stream(IntervalStream::new(turns), (), ());
        std::future::ready(Ok(rechecker))
    }
}

impl<S: RecheckStore> Message<StreamMessage<Instant, (), ()>> for Rechecker<S> {
    type Reply = ();

    async fn handle(
        &mut self,
        turn: StreamMessage<Instant, (), ()>,
        _: &mut Context<Self, Self::Reply>,
    ) {
        if let StreamMessage::Next(_) = turn {
            self.take_turn().await;
        }
    }
}

#[cfg(test)]
mod tests;
