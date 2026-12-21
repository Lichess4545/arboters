use std::time::Duration;

use crate::lichess::{GameId, GameState};

pub trait Games: Send + Sync + 'static {
    type Error: std::error::Error + Send + Sync + 'static;

    fn state(
        &self,
        id: &GameId,
        timeout: Duration,
    ) -> impl Future<Output = Result<GameState, Self::Error>> + Send;
}
