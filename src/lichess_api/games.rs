use std::time::Duration;

use reqwest::StatusCode;
use reqwest::header::{ACCEPT, HeaderValue};
use serde::Deserialize;
use time::OffsetDateTime;

use crate::game_monitor::{LichessError, PlayedGames};
use crate::lichess::{Clock, Color, Game, GameId, GameState, Player, Speed, UserId, Variant};

use super::Lichess;
use super::status::{ImpossibleStatus, StatusName};

const GAMES_USER_PATH: &str = "api/games/user/";
const NDJSON: HeaderValue = HeaderValue::from_static("application/x-ndjson");

#[derive(Clone, Debug, PartialEq, Eq)]
struct GamesUserQuery {
    vs: UserId,
    since: OffsetDateTime,
}

impl GamesUserQuery {
    fn params(&self) -> [(&'static str, String); 5] {
        [
            ("vs", self.vs.to_string()),
            ("since", epoch_millis(self.since).to_string()),
            ("finished", true.to_string()),
            ("ongoing", true.to_string()),
            ("moves", false.to_string()),
        ]
    }
}

const fn epoch_millis(at: OffsetDateTime) -> i128 {
    at.unix_timestamp_nanos() / 1_000_000
}

#[derive(Debug, thiserror::Error)]
enum GamesUserError {
    #[error("rate limited by lichess")]
    RateLimited,
    #[error("lichess answered with status {0}")]
    UnexpectedStatus(StatusCode),
    #[error("lichess request failed")]
    Request(#[from] reqwest::Error),
    #[error("could not read a lichess game: {line}")]
    Undecodable {
        line: String,
        #[source]
        source: serde_json::Error,
    },
}

impl From<GamesUserError> for LichessError {
    fn from(error: GamesUserError) -> Self {
        match error {
            GamesUserError::RateLimited => Self::RateLimited,
            GamesUserError::Undecodable { .. } => Self::Undecodable(Box::new(error)),
            GamesUserError::UnexpectedStatus(_) | GamesUserError::Request(_) => {
                Self::Unavailable(Box::new(error))
            }
        }
    }
}

impl PlayedGames for Lichess {
    async fn between(
        &self,
        white: &UserId,
        black: &UserId,
        since: OffsetDateTime,
        timeout: Duration,
    ) -> Result<Vec<GameState>, LichessError> {
        let query = GamesUserQuery {
            vs: black.clone(),
            since,
        };
        Ok(self.games_user(white, &query, timeout).await?)
    }
}

impl Lichess {
    async fn games_user(
        &self,
        username: &UserId,
        query: &GamesUserQuery,
        timeout: Duration,
    ) -> Result<Vec<GameState>, GamesUserError> {
        let response = self
            .games_user_request(username, query)
            .timeout(timeout)
            .send()
            .await?;
        match response.status() {
            StatusCode::OK => decode_lines(&response.text().await?),
            StatusCode::TOO_MANY_REQUESTS => Err(GamesUserError::RateLimited),
            status => Err(GamesUserError::UnexpectedStatus(status)),
        }
    }

    #[expect(clippy::expect_used)]
    fn games_user_request(
        &self,
        username: &UserId,
        query: &GamesUserQuery,
    ) -> reqwest::RequestBuilder {
        let path = format!("{GAMES_USER_PATH}{username}");
        self.authorized(
            self.http
                .get(self.site.join(&path).expect("relative path of a user id"))
                .header(ACCEPT, NDJSON)
                .query(&query.params()),
        )
    }
}

#[derive(Debug, Deserialize)]
struct ExportedGame {
    id: GameId,
    rated: bool,
    variant: Variant,
    speed: Speed,
    clock: Option<Clock>,
    status: StatusName,
    players: ExportedPlayers,
    winner: Option<Color>,
    #[serde(
        rename = "createdAt",
        default,
        with = "time::serde::timestamp::milliseconds::option"
    )]
    created_at: Option<OffsetDateTime>,
}

#[derive(Debug, Deserialize)]
struct ExportedPlayers {
    white: ExportedPlayer,
    black: ExportedPlayer,
}

#[derive(Debug, Deserialize)]
struct ExportedPlayer {
    user: ExportedUser,
    rating: Option<u16>,
}

#[derive(Debug, Deserialize)]
struct ExportedUser {
    id: UserId,
}

impl From<ExportedPlayer> for Player {
    fn from(player: ExportedPlayer) -> Self {
        Self {
            user_id: player.user.id,
            rating: player.rating,
        }
    }
}

impl TryFrom<ExportedGame> for GameState {
    type Error = ImpossibleStatus;

    fn try_from(game: ExportedGame) -> Result<Self, Self::Error> {
        Ok(Self {
            status: game.status.with_winner(game.winner)?,
            game: Game {
                id: game.id,
                white: game.players.white.into(),
                black: game.players.black.into(),
                speed: game.speed,
                rated: game.rated,
                variant: game.variant,
                clock: game.clock,
                created_at: game.created_at,
            },
        })
    }
}

fn decode_lines(body: &str) -> Result<Vec<GameState>, GamesUserError> {
    body.lines()
        .filter(|line| !line.trim().is_empty())
        .map(decode)
        .collect()
}

fn decode(line: &str) -> Result<GameState, GamesUserError> {
    exported_game(line).map_err(|source| GamesUserError::Undecodable {
        line: line.to_owned(),
        source,
    })
}

pub(super) fn exported_game(json: &str) -> Result<GameState, serde_json::Error> {
    serde_json::from_str::<ExportedGame>(json)
        .and_then(|game| GameState::try_from(game).map_err(serde::de::Error::custom))
}
