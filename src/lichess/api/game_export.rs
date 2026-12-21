use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{ACCEPT, HeaderValue};

use crate::lichess::{GameId, GameState};
use crate::telemetry::metrics::measured;

use super::games::exported_game;
use super::{Api, LICHESS};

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

impl Api {
    #[expect(clippy::expect_used)]
    pub async fn game_export(
        &self,
        id: &GameId,
        timeout: Duration,
    ) -> Result<GameState, GameExportError> {
        let path = format!("{GAME_EXPORT_PATH}{id}");
        let request = self
            .http
            .get(self.site.join(&path).expect("relative path of a game id"))
            .header(ACCEPT, JSON)
            .query(&WITHOUT_MOVES)
            .timeout(timeout);
        let response = measured(LICHESS, "game_export", self.authorized(request).send()).await?;
        match response.status() {
            StatusCode::OK => Ok(exported_game(&response.text().await?)?),
            status => Err(GameExportError::UnexpectedStatus(status)),
        }
    }
}
