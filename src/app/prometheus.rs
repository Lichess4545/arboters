use std::convert::Infallible;
use std::time::Duration;

use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::message::{Context, Message, StreamMessage};
use metrics::{describe_gauge, gauge};
use metrics_exporter_prometheus::{BuildError, PrometheusBuilder, PrometheusHandle};
use metrics_process::Collector;
use sqlx::PgPool;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_metrics::{RuntimeMetricsReporter, RuntimeMetricsReporterBuilder};
use tokio_stream::wrappers::IntervalStream;

use crate::telemetry::{self, actor_name};
use crate::{
    accounts, commands, game_monitor, health, heltour, league_games, responses, scheduling,
    signups, subscriptions, zulip,
};

use super::{database, http};

const SAMPLING_INTERVAL: Duration = Duration::from_secs(15);
const SECONDS_BUCKETS: [f64; 14] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0, 30.0, 60.0, 120.0,
];
const BUILD_INFO: &str = "arboters_build_info";
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn install() -> Result<PrometheusHandle, BuildError> {
    let prometheus = PrometheusBuilder::new()
        .with_recommended_naming(true)
        .set_buckets(&SECONDS_BUCKETS)?
        .install_recorder()?;
    describe_every_metric();
    record_build();
    Ok(prometheus)
}

fn describe_every_metric() {
    http::metrics::describe();
    database::metrics::describe();
    telemetry::metrics::describe();
    accounts::metrics::describe();
    commands::metrics::describe();
    game_monitor::metrics::describe();
    health::metrics::describe();
    heltour::metrics::describe();
    league_games::metrics::describe();
    responses::metrics::describe();
    scheduling::metrics::describe();
    signups::metrics::describe();
    subscriptions::metrics::describe();
    zulip::metrics::describe();
}

fn record_build() {
    describe_gauge!(BUILD_INFO, "Always 1, labelled with the running version");
    gauge!(BUILD_INFO, "version" => VERSION).set(1);
}

#[derive(Debug)]
pub struct Sampler {
    prometheus: PrometheusHandle,
    process: Collector,
    runtime: RuntimeMetricsReporter,
    pool: PgPool,
}

impl Sampler {
    #[must_use]
    pub fn new(prometheus: PrometheusHandle, pool: PgPool) -> Self {
        let process = Collector::default();
        process.describe();
        Self {
            prometheus,
            process,
            runtime: RuntimeMetricsReporterBuilder::default().describe().build(),
            pool,
        }
    }

    fn sample(&mut self) {
        self.process.collect();
        self.runtime.run_once();
        database::metrics::sample(&self.pool);
        self.prometheus.run_upkeep();
    }
}

impl Actor for Sampler {
    type Args = Self;
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        sampler: Self,
        sampler_ref: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        let mut ticks = tokio::time::interval(SAMPLING_INTERVAL);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Skip);
        sampler_ref.attach_stream(IntervalStream::new(ticks), (), ());
        std::future::ready(Ok(sampler))
    }
}

impl Message<StreamMessage<Instant, (), ()>> for Sampler {
    type Reply = ();

    fn handle(
        &mut self,
        tick: StreamMessage<Instant, (), ()>,
        _: &mut Context<Self, Self::Reply>,
    ) -> impl Future<Output = Self::Reply> + Send {
        if let StreamMessage::Next(_) = tick {
            self.sample();
        }
        std::future::ready(())
    }
}
