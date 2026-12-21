mod config;
mod postgres;

use std::convert::Infallible;
use std::time::Duration;

use backon::{ExponentialBuilder, Retryable};
use futures::future::OptionFuture;
use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::error::ActorStopReason;
use kameo::message::{Context, Message, StreamMessage};
use reqwest::StatusCode;
use tokio::sync::watch;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_stream::wrappers::IntervalStream;

use crate::lichess;
use crate::telemetry::actor_name;
pub use config::Config;

const POSTGRES: &str = "Postgres";
const HELTOUR: &str = "Heltour";
const LICHESS: &str = "Lichess";
const ZULIP: &str = "Zulip";

pub trait Check<Found = ()>: Send + Sync + 'static {
    fn check(&self) -> impl Future<Output = Result<Found, Failure>> + Send;
}

#[derive(Debug, thiserror::Error)]
pub enum Failure {
    #[error("{}", .0.error)]
    Unavailable(Unavailable),
    #[error("{0}")]
    Fatal(String),
}

impl Failure {
    pub fn recoverable(error: impl Into<anyhow::Error>) -> Self {
        Self::unavailable(Recovery::Recoverable, error)
    }

    pub fn needs_a_person(error: impl Into<anyhow::Error>) -> Self {
        Self::unavailable(Recovery::NeedsAPerson, error)
    }

    pub fn refused(status: StatusCode, error: impl Into<anyhow::Error>) -> Self {
        match status {
            StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS => Self::recoverable(error),
            status if status.is_client_error() => Self::needs_a_person(error),
            _ => Self::recoverable(error),
        }
    }

    fn fatal(error: impl Into<anyhow::Error>) -> Self {
        Self::Fatal(described(error))
    }

    fn unavailable(recovery: Recovery, error: impl Into<anyhow::Error>) -> Self {
        Self::Unavailable(Unavailable {
            recovery,
            error: described(error),
        })
    }

    const fn is_recoverable(&self) -> bool {
        matches!(
            self,
            Self::Unavailable(Unavailable {
                recovery: Recovery::Recoverable,
                ..
            })
        )
    }
}

fn described(error: impl Into<anyhow::Error>) -> String {
    format!("{:#}", error.into())
}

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
pub struct HealthCheck<P, H, L, Z> {
    config: Config,
    health: watch::Sender<Option<Health>>,
    token_owner: watch::Sender<Option<lichess::UserId>>,
    postgres: P,
    heltour: H,
    lichess: Option<L>,
    zulip: Z,
}

impl<P: Check, H: Check, L: Check<lichess::UserId>, Z: Check> HealthCheck<P, H, L, Z> {
    #[must_use]
    pub fn new(config: Config, postgres: P, heltour: H, lichess: Option<L>, zulip: Z) -> Self {
        Self {
            config,
            health: watch::Sender::new(None),
            token_owner: watch::Sender::new(None),
            postgres,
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
        let (postgres, heltour, lichess, zulip) = tokio::join!(
            self.check(POSTGRES, &self.postgres),
            self.check(HELTOUR, &self.heltour),
            OptionFuture::from(
                self.lichess
                    .as_ref()
                    .map(|lichess| self.check(LICHESS, lichess))
            ),
            self.check(ZULIP, &self.zulip),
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

    async fn check<T>(
        &self,
        service: &str,
        checked: &impl Check<T>,
    ) -> Result<Result<T, Unavailable>, String> {
        let timeout = self.config.timeout;
        let backoff = ExponentialBuilder::new()
            .with_min_delay(self.config.initial_backoff)
            .without_max_delay()
            .with_max_times(self.config.retries);
        let outcome = (|| within(timeout, checked.check()))
            .retry(backoff)
            .sleep(tokio::time::sleep)
            .when(Failure::is_recoverable)
            .notify(|failure, delay| {
                tracing::warn!(%service, error = %failure, retry_in_seconds = delay.as_secs_f64(), "health check failed");
            })
            .await;
        match outcome {
            Ok(found) => Ok(Ok(found)),
            Err(Failure::Unavailable(unavailable)) => Ok(Err(unavailable)),
            Err(Failure::Fatal(error)) => {
                tracing::error!(%service, %error, "health check failed; exiting");
                Err(format!("{service} failed its health check: {error}"))
            }
        }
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
            Err(Failure::recoverable(anyhow::anyhow!(
                "no answer within {timeout:?}"
            )))
        })
}

impl<P: Check, H: Check, L: Check<lichess::UserId>, Z: Check> Actor for HealthCheck<P, H, L, Z> {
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

impl<P: Check, H: Check, L: Check<lichess::UserId>, Z: Check>
    Message<StreamMessage<Instant, (), ()>> for HealthCheck<P, H, L, Z>
{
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
