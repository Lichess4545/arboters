use std::time::Duration;

use backon::{BackoffBuilder, ExponentialBackoff, ExponentialBuilder};
use futures::{Stream, StreamExt};
use kameo::actor::{Recipient, WeakRecipient};
use tokio::task::JoinHandle;

use crate::lichess::{self, GameState};
use crate::telemetry::cause_of;

use super::{FeedEvent, GameFeeds, LichessError, StreamConnected};

#[derive(Debug)]
pub struct Connection {
    task: JoinHandle<()>,
}

impl Connection {
    pub fn open<G: GameFeeds>(
        feeds: G,
        user_ids: Vec<lichess::UserId>,
        config: lichess::StreamConfig,
        games: WeakRecipient<GameState>,
        connected: Recipient<StreamConnected>,
    ) -> Self {
        let watching = Watching {
            feeds,
            user_ids,
            config,
            games,
            connected,
        };
        Self {
            #[expect(
                clippy::disallowed_methods,
                reason = "an actor that needs a task for a stream or a socket owns the task's `JoinHandle` and ends the task when it stops: agents/actors/long-running-work.md"
            )]
            task: tokio::spawn(watching.supervise()),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        self.task.abort();
    }
}

enum Relay {
    Ended,
    Failed(LichessError),
    ObserverGone,
}

struct Watching<G> {
    feeds: G,
    user_ids: Vec<lichess::UserId>,
    config: lichess::StreamConfig,
    games: WeakRecipient<GameState>,
    connected: Recipient<StreamConnected>,
}

impl<G: GameFeeds> Watching<G> {
    async fn supervise(self) {
        let reconnect_delays = self.reconnect_delays();
        let mut upcoming_delays = reconnect_delays.build();
        loop {
            let failure = match self
                .connect_and_relay(reconnect_delays, &mut upcoming_delays)
                .await
            {
                Relay::ObserverGone => return,
                Relay::Ended => None,
                Relay::Failed(error) => Some(error),
            };
            let delay = self.delay_after(failure.as_ref(), upcoming_delays.next());
            self.log_reconnect(failure.as_ref(), delay);
            tokio::time::sleep(delay).await;
        }
    }

    const fn reconnect_delays(&self) -> ExponentialBuilder {
        ExponentialBuilder::new()
            .with_min_delay(self.config.initial_backoff)
            .with_max_delay(self.config.max_backoff)
            .without_max_times()
    }

    async fn connect_and_relay(
        &self,
        reconnect_delays: ExponentialBuilder,
        upcoming_delays: &mut ExponentialBackoff,
    ) -> Relay {
        let connected = self
            .feeds
            .follow(
                &self.user_ids,
                self.config.inactivity_timeout,
                self.config.max_line_bytes,
            )
            .await;
        match connected {
            Ok(feed) => {
                self.report_connected().await;
                relay(feed, &self.games, reconnect_delays, upcoming_delays).await
            }
            Err(error) => Relay::Failed(error),
        }
    }

    async fn report_connected(&self) {
        let watched_users = self.user_ids.len();
        tracing::info!(watched_users, "game feed connected");
        let report = StreamConnected {
            players: watched_users,
        };
        if self.connected.tell(report).await.is_err() {
            tracing::warn!(watched_users, "stream connection listener is not running");
        }
    }

    fn delay_after(&self, failure: Option<&LichessError>, backoff: Option<Duration>) -> Duration {
        let delay = backoff.unwrap_or(self.config.max_backoff);
        match failure {
            Some(LichessError::RateLimited) => delay.max(self.config.rate_limit_backoff),
            _ => delay,
        }
    }

    fn log_reconnect(&self, failure: Option<&LichessError>, delay: Duration) {
        let retry_in_seconds = delay.as_secs_f64();
        let watched_users = self.user_ids.len();
        match failure {
            Some(error @ LichessError::Undecodable(_)) => {
                tracing::error!(error = %error, error.cause = cause_of(error), retry_in_seconds, watched_users, "could not read the game feed");
            }
            Some(error) => {
                tracing::warn!(error = %error, error.cause = cause_of(error), retry_in_seconds, watched_users, "game feed failed");
            }
            None => {
                tracing::info!(retry_in_seconds, watched_users, "game feed ended");
            }
        }
    }
}

async fn relay(
    mut feed: impl Stream<Item = Result<FeedEvent, LichessError>> + Unpin,
    games: &WeakRecipient<GameState>,
    reconnect_delays: ExponentialBuilder,
    upcoming_delays: &mut ExponentialBackoff,
) -> Relay {
    loop {
        match feed.next().await {
            None => return Relay::Ended,
            Some(Err(error)) => return Relay::Failed(error),
            Some(Ok(FeedEvent::Heartbeat)) => *upcoming_delays = reconnect_delays.build(),
            Some(Ok(FeedEvent::Game(state))) => {
                *upcoming_delays = reconnect_delays.build();
                let Some(observer) = games.upgrade() else {
                    return Relay::ObserverGone;
                };
                if observer.tell(state).await.is_err() {
                    return Relay::ObserverGone;
                }
            }
        }
    }
}
