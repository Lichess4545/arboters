use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{ACCEPT, HeaderValue};

use crate::league_games::Games;
use crate::lichess::{GameId, GameState};

use super::Lichess;
use super::games::exported_game;

const GAME_EXPORT_PATH: &str = "game/export/";
const JSON: HeaderValue = HeaderValue::from_static("application/json");
const WITHOUT_MOVES: [(&str, &str); 1] = [("moves", "false")];

#[derive(Debug, thiserror::Error)]
pub enum GameExportError {
    #[error("lichess answered with status {0}")]
    UnexpectedStatus(StatusCode),
    #[error("lichess request failed")]
    Request(#[from] reqwest::Error),
    #[error("could not read the lichess game")]
    Undecodable(#[from] serde_json::Error),
}

impl Games for Lichess {
    type Error = GameExportError;

    #[expect(clippy::expect_used)]
    async fn state(&self, id: &GameId, timeout: Duration) -> Result<GameState, GameExportError> {
        let path = format!("{GAME_EXPORT_PATH}{id}");
        let request = self
            .http
            .get(self.site.join(&path).expect("relative path of a game id"))
            .header(ACCEPT, JSON)
            .query(&WITHOUT_MOVES)
            .timeout(timeout);
        let response = self.authorized(request).send().await?;
        match response.status() {
            StatusCode::OK => Ok(exported_game(&response.text().await?)?),
            status => Err(GameExportError::UnexpectedStatus(status)),
        }
    }
}
