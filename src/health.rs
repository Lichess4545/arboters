mod checks;
mod config;

use std::convert::Infallible;
use std::time::Duration;

use backon::{ExponentialBuilder, Retryable};
use futures::future::OptionFuture;
use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::error::ActorStopReason;
use kameo::message::{Context, Message, StreamMessage};
use sqlx::PgPool;
use tokio::sync::watch;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_stream::wrappers::IntervalStream;

use crate::heltour::Heltour;
use crate::lichess;
use crate::lichess_api::Lichess;
use crate::telemetry::actor_name;
use crate::zulip;
use checks::{Failure, Outcome};
pub use config::Config;

const POSTGRES: &str = "Postgres";
const HELTOUR: &str = "Heltour";
const LICHESS: &str = "Lichess";
const ZULIP: &str = "Zulip";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Health {
    pub postgres: Availability,
    pub heltour: Availability,
    pub lichess: Option<Availability>,
    pub zulip: Availability,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Availability {
    Available,
    Unavailable(Unavailable),
}

impl Availability {
    #[must_use]
    pub const fn unavailable(&self) -> Option<&Unavailable> {
        match self {
            Self::Available => None,
            Self::Unavailable(unavailable) => Some(unavailable),
        }
    }

    fn of<T>(checked: Result<T, Unavailable>) -> Self {
        checked.map_or_else(Self::Unavailable, |_| Self::Available)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unavailable {
    pub recovery: Recovery,
    pub error: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recovery {
    Recoverable,
    NeedsAPerson,
}

#[derive(Debug)]
pub struct HealthCheck {
    config: Config,
    health: watch::Sender<Option<Health>>,
    token_owner: watch::Sender<Option<lichess::UserId>>,
    pool: PgPool,
    heltour: Heltour,
    lichess: Option<Lichess>,
    zulip: zulip::Api,
}

impl HealthCheck {
    #[must_use]
    pub fn new(
        config: Config,
        pool: PgPool,
        heltour: Heltour,
        lichess: Option<Lichess>,
        zulip: zulip::Api,
    ) -> Self {
        Self {
            config,
            health: watch::Sender::new(None),
            token_owner: watch::Sender::new(None),
            pool,
            heltour,
            lichess,
            zulip,
        }
    }

    #[must_use]
    pub fn health(&self) -> watch::Receiver<Option<Health>> {
        self.health.subscribe()
    }

    #[must_use]
    pub fn token_owner(&self) -> watch::Receiver<Option<lichess::UserId>> {
        self.token_owner.subscribe()
    }

    pub async fn stopped(health: &ActorRef<Self>) -> anyhow::Error {
        match health.wait_for_shutdown_result().await {
            Ok(ActorStopReason::Panicked(error)) => error
                .with_str(|cause| anyhow::anyhow!("{cause}"))
                .unwrap_or_else(|| anyhow::anyhow!("health stopped: {error}")),
            _ => anyhow::anyhow!("health stopped unexpectedly"),
        }
    }

    async fn check_everything(&self) -> Result<(), String> {
        let (postgres, heltour, lichess, zulip) =
            tokio::join!(
                self.check(POSTGRES, || checks::read_our_tables(&self.pool)),
                self.check(HELTOUR, || checks::test_heltour_token(&self.heltour)),
                OptionFuture::from(self.lichess.as_ref().map(|lichess| {
                    self.check(LICHESS, || checks::lichess_token_owner(lichess))
                })),
                self.check(ZULIP, || checks::find_zulip_bot(&self.zulip)),
            );
        let (postgres, heltour, lichess, zulip) =
            (postgres?, heltour?, lichess.transpose()?, zulip?);
        let token_owner = lichess.clone().and_then(Result::ok);
        let health = Health {
            postgres: Availability::of(postgres),
            heltour: Availability::of(heltour),
            lichess: lichess.map(Availability::of),
            zulip: Availability::of(zulip),
        };
        self.publish(health, token_owner);
        Ok(())
    }

    async fn check<T, F: Future<Output = Result<T, Failure>>>(
        &self,
        service: &str,
        mut check: impl FnMut() -> F,
    ) -> Result<Result<T, Unavailable>, String> {
        let timeout = self.config.timeout;
        let backoff = ExponentialBuilder::new()
            .with_min_delay(self.config.initial_backoff)
            .without_max_delay()
            .with_max_times(self.config.retries);
        let checked = (|| within(timeout, check()))
            .retry(backoff)
            .sleep(tokio::time::sleep)
            .when(|failure| failure.outcome == Outcome::Retry)
            .notify(|failure, delay| {
                tracing::warn!(%service, error = %failure.error, retry_in_seconds = delay.as_secs_f64(), "health check failed");
            })
            .await;
        availability(service, checked)
    }

    fn publish(&self, health: Health, token_owner: Option<lichess::UserId>) {
        if self.health.borrow().as_ref() != Some(&health) {
            log_change(&health, token_owner.as_ref());
            self.token_owner.send_if_modified(|published| {
                let changed = *published != token_owner;
                *published = token_owner;
                changed
            });
            self.health.send_replace(Some(health));
        }
    }
}

fn log_change(health: &Health, token_owner: Option<&lichess::UserId>) {
    tracing::info!(
        postgres = state_of(&health.postgres),
        heltour = state_of(&health.heltour),
        lichess = health.lichess.as_ref().map_or("unchecked", state_of),
        zulip = state_of(&health.zulip),
        lichess_token_owner = token_owner.map(display),
        "health changed"
    );
    for (service, unavailable) in unavailable_services(health) {
        tracing::warn!(service, error = %unavailable.error, recovery = ?unavailable.recovery, "service unavailable");
    }
}

fn unavailable_services(health: &Health) -> impl Iterator<Item = (&'static str, &Unavailable)> {
    [
        (POSTGRES, health.postgres.unavailable()),
        (HELTOUR, health.heltour.unavailable()),
        (
            LICHESS,
            health.lichess.as_ref().and_then(Availability::unavailable),
        ),
        (ZULIP, health.zulip.unavailable()),
    ]
    .into_iter()
    .filter_map(|(service, unavailable)| Some((service, unavailable?)))
}

const fn state_of(availability: &Availability) -> &'static str {
    match availability {
        Availability::Available => "available",
        Availability::Unavailable(Unavailable {
            recovery: Recovery::Recoverable,
            ..
        }) => "unavailable",
        Availability::Unavailable(Unavailable {
            recovery: Recovery::NeedsAPerson,
            ..
        }) => "needs_a_person",
    }
}

async fn within<T>(
    timeout: Duration,
    check: impl Future<Output = Result<T, Failure>>,
) -> Result<T, Failure> {
    tokio::time::timeout(timeout, check)
        .await
        .unwrap_or_else(|_| {
            Err(Failure::retry(anyhow::anyhow!(
                "no answer within {timeout:?}"
            )))
        })
}

fn availability<T>(
    service: &str,
    checked: Result<T, Failure>,
) -> Result<Result<T, Unavailable>, String> {
    let unavailable = |recovery, error| Err(Unavailable { recovery, error });
    match checked {
        Ok(value) => Ok(Ok(value)),
        Err(Failure {
            outcome: Outcome::Retry,
            error,
        }) => Ok(unavailable(Recovery::Recoverable, error)),
        Err(Failure {
            outcome: Outcome::Report,
            error,
        }) => Ok(unavailable(Recovery::NeedsAPerson, error)),
        Err(Failure {
            outcome: Outcome::Exit,
            error,
        }) => {
            tracing::error!(%service, %error, "health check failed; exiting");
            Err(format!("{service} failed its health check: {error}"))
        }
    }
}

impl Actor for HealthCheck {
    type Args = Self;
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        health: Self,
        health_ref: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        let mut ticks = tokio::time::interval(health.config.interval);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        health_ref.attach_stream(IntervalStream::new(ticks), (), ());
        std::future::ready(Ok(health))
    }
}

impl Message<StreamMessage<Instant, (), ()>> for HealthCheck {
    type Reply = Result<(), String>;

    async fn handle(
        &mut self,
        tick: StreamMessage<Instant, (), ()>,
        _: &mut Context<Self, Self::Reply>,
    ) -> Self::Reply {
        match tick {
            StreamMessage::Next(_) => self.check_everything().await,
            StreamMessage::Started(()) | StreamMessage::Finished(()) => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests;
