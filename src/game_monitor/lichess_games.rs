use std::error::Error;
use std::time::Duration;

use futures::Stream;
use time::OffsetDateTime;

use crate::lichess::{GameState, UserId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FeedEvent {
    Heartbeat,
    Game(GameState),
}

#[derive(Debug, thiserror::Error)]
pub enum LichessError {
    #[error("rate limited by lichess")]
    RateLimited,
    #[error(transparent)]
    Undecodable(Box<dyn Error + Send + Sync>),
    #[error(transparent)]
    Unavailable(Box<dyn Error + Send + Sync>),
}

pub trait GameFeeds: Clone + Send + Sync + 'static {
    type Feed: Stream<Item = Result<FeedEvent, LichessError>> + Send + Unpin;

    fn follow(
        &self,
        players: &[UserId],
        inactivity_timeout: Duration,
        max_line_bytes: usize,
    ) -> impl Future<Output = Result<Self::Feed, LichessError>> + Send;
}

pub trait PlayedGames: Send + Sync + 'static {
    fn between(
        &self,
        white: &UserId,
        black: &UserId,
        since: OffsetDateTime,
        timeout: Duration,
    ) -> impl Future<Output = Result<Vec<GameState>, LichessError>> + Send;
}
