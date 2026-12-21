use std::time::Duration;

use backon::{ExponentialBuilder, Retryable};
use reqwest::header::AUTHORIZATION;
use reqwest::{Method, RequestBuilder, Response, StatusCode};
use secrecy::{ExposeSecret, SecretString};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, UtcOffset};
use url::Url;

use crate::accounts::LeagueSiteUser;
use crate::chat::{ChatUserId, Email};
use crate::lichess;
use crate::telemetry::cause_of;
use crate::telemetry::metrics::measured;

use super::active_leagues::ActiveLeagues;
use super::league::{self, League};
use super::pairing::{CurrentRound, Pairing, Round, RoundId};
use super::{Config, metrics};

const HELTOUR: &str = "Heltour";
const CHAT_ACCOUNT_TIMEOUT: Duration = Duration::from_secs(30);
const LEAGUES_PATH: &str = "v2/leagues/";
const ONLY_ACTIVE: [(&str, &str); 1] = [("active", "true")];
const PLAYER_BY_EMAIL_PATH: &str = "v2/players/by-email/";
const PLAYER_BY_EMAIL_TIMEOUT: Duration = Duration::from_secs(30);
const PLAYERS_PATH: &str = "v2/players/";
const PLAYERS_BY_CHAT_USER_PATH: &str = "v2/players/by-chat-user/";
const TOKEN_TEST_PATH: &str = "v2/token/test/";
const UPDATE_PAIRING_PATH: &str = "update_pairing/";

#[derive(Debug, thiserror::Error)]
#[error("could not read from Heltour")]
pub struct ReadError(#[from] reqwest::Error);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum PairingResult {
    #[serde(rename = "1-0")]
    WhiteWon,
    #[serde(rename = "1/2-1/2")]
    Draw,
    #[serde(rename = "0-1")]
    BlackWon,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairingUpdate {
    pub league: league::Tag,
    pub white: lichess::UserId,
    pub black: lichess::UserId,
    pub game_link: Url,
    pub result: Option<PairingResult>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairingSchedule {
    pub league: league::Tag,
    pub white: lichess::UserId,
    pub black: lichess::UserId,
    pub at: OffsetDateTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    NoMatchingRounds,
    NotFound,
    Ambiguous,
    GameLinkConflict,
    ResultAlreadySet,
}

#[derive(Debug, thiserror::Error)]
pub enum UpdatePairingError {
    #[error("Heltour refused to update the pairing: {0:?}")]
    Refused(Refusal),
    #[error("could not ask Heltour to update the pairing")]
    Request(#[from] reqwest::Error),
}

impl UpdatePairingError {
    fn may_pass_on_its_own(&self) -> bool {
        match self {
            Self::Refused(_) => false,
            Self::Request(error) => request_may_pass_on_its_own(error),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum FindPlayerError {
    #[error("more than one heltour player has the email")]
    Ambiguous,
    #[error("heltour does not take the email for an email address")]
    NotAnEmail,
    #[error("could not ask heltour for the player with the email")]
    Request(#[from] reqwest::Error),
}

#[derive(Debug, thiserror::Error)]
#[error("could not ask heltour whom it links a Lichess account to")]
pub struct ChatAccountError(#[from] reqwest::Error);

#[derive(Serialize)]
struct ChatUserBody {
    #[serde(rename = "chatUserId")]
    chat_user_id: String,
}

#[derive(Deserialize)]
struct ChatAccountAnswer {
    #[serde(rename = "chatUserId")]
    chat_user_id: Option<LeagueSiteUser>,
}

#[derive(Deserialize)]
struct HeldChatAccountAnswer {
    #[serde(rename = "chatUserId")]
    chat_user_id: LeagueSiteUser,
}

#[derive(Deserialize)]
struct ChatUserPlayersAnswer {
    players: Vec<PlayerAnswer>,
}

#[derive(Serialize)]
struct EmailBody<'a> {
    email: &'a str,
}

#[derive(Deserialize)]
struct PlayerAnswer {
    id: lichess::UserId,
}

#[derive(Serialize)]
struct UpdatePairingForm<'a> {
    league: &'a str,
    white: &'a str,
    black: &'a str,
    game_link: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<PairingResult>,
    strict: bool,
}

#[derive(Serialize)]
struct SchedulePairingForm<'a> {
    league: &'a str,
    white: &'a str,
    black: &'a str,
    datetime: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SchedulePairingAnswer {
    Refused { error: Refusal },
    Scheduled { reversed: bool },
}

#[derive(Deserialize)]
struct LeaguesAnswer {
    leagues: Vec<League>,
}

#[derive(Deserialize)]
struct RoundsAnswer {
    rounds: Vec<Round>,
}

#[derive(Deserialize)]
struct RoundPairingsAnswer {
    pairings: Vec<PairingAnswer>,
}

#[derive(Deserialize)]
struct PairingAnswer {
    players: PlayersAnswer,
    #[serde(
        rename = "scheduledAt",
        default,
        with = "time::serde::timestamp::milliseconds::option"
    )]
    scheduled: Option<OffsetDateTime>,
}

#[derive(Deserialize)]
struct PlayersAnswer {
    white: SideAnswer,
    black: SideAnswer,
}

#[derive(Deserialize)]
struct SideAnswer {
    user: Option<UserAnswer>,
}

#[derive(Deserialize)]
struct UserAnswer {
    id: lichess::UserId,
}

impl PairingAnswer {
    fn into_pairing(self) -> Option<Pairing> {
        Some(Pairing {
            white: self.players.white.user?.id,
            black: self.players.black.user?.id,
            scheduled: self.scheduled,
        })
    }
}

#[derive(Deserialize)]
struct UpdatePairingAnswer {
    error: Option<Refusal>,
}

#[derive(Clone, Debug)]
pub struct Heltour {
    http: reqwest::Client,
    base_url: Url,
    token: SecretString,
    update_timeout: Duration,
    update_backoff: ExponentialBuilder,
}

impl Heltour {
    #[must_use]
    pub fn new(http: reqwest::Client, config: &Config) -> Self {
        Self {
            http,
            base_url: config.base_url.clone(),
            token: config.token.clone(),
            update_timeout: config.update_timeout,
            update_backoff: ExponentialBuilder::new()
                .with_min_delay(config.update_initial_backoff)
                .without_max_delay()
                .with_max_times(config.update_retries),
        }
    }

    #[expect(clippy::expect_used)]
    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.http
            .request(
                method,
                self.base_url.join(path).expect("relative path of slugs"),
            )
            .header(
                AUTHORIZATION,
                format!("Token {}", self.token.expose_secret()),
            )
    }

    pub async fn test_token(&self) -> reqwest::Result<()> {
        send("test_token", self.request(Method::GET, TOKEN_TEST_PATH))
            .await
            .map(drop)
    }

    fn read(&self, path: &str, timeout: Duration) -> RequestBuilder {
        self.request(Method::GET, path).timeout(timeout)
    }

    pub async fn active_leagues(&self, timeout: Duration) -> Result<ActiveLeagues, ReadError> {
        let request = self.read(LEAGUES_PATH, timeout).query(&ONLY_ACTIVE);
        let answer: LeaguesAnswer = answer("active_leagues", request).await?;
        Ok(ActiveLeagues {
            leagues: answer.leagues,
        })
    }

    pub async fn current_rounds(
        &self,
        league: &league::Tag,
        now: OffsetDateTime,
        timeout: Duration,
    ) -> Result<Vec<CurrentRound>, ReadError> {
        let mut current = Vec::new();
        for round in self.active_rounds(league, timeout).await? {
            if round.has_ended_by(now) {
                continue;
            }
            current.push(CurrentRound {
                round,
                pairings: self.pairings(league, round.id, timeout).await?,
            });
        }
        Ok(current)
    }

    pub async fn scheduled_time(
        &self,
        league: &league::Tag,
        players: [&lichess::UserId; 2],
        timeout: Duration,
    ) -> Result<Option<OffsetDateTime>, ReadError> {
        let rounds = self
            .current_rounds(league, OffsetDateTime::now_utc(), timeout)
            .await?;
        Ok(rounds
            .iter()
            .flat_map(|round| &round.pairings)
            .find(|pairing| players.contains(&&pairing.white) && players.contains(&&pairing.black))
            .and_then(|pairing| pairing.scheduled))
    }

    async fn active_rounds(
        &self,
        league: &league::Tag,
        timeout: Duration,
    ) -> Result<Vec<Round>, ReadError> {
        let path = format!("{LEAGUES_PATH}{league}/rounds/");
        let request = self.read(&path, timeout).query(&ONLY_ACTIVE);
        let answer: RoundsAnswer = answer("active_rounds", request).await?;
        Ok(answer.rounds)
    }

    async fn pairings(
        &self,
        league: &league::Tag,
        round: RoundId,
        timeout: Duration,
    ) -> Result<Vec<Pairing>, ReadError> {
        let path = format!("{LEAGUES_PATH}{league}/rounds/{round}/");
        let answer: RoundPairingsAnswer = answer("pairings", self.read(&path, timeout)).await?;
        Ok(answer
            .pairings
            .into_iter()
            .filter_map(PairingAnswer::into_pairing)
            .collect())
    }

    pub async fn player_with_email(
        &self,
        email: &Email,
    ) -> Result<Option<lichess::UserId>, FindPlayerError> {
        let request = self
            .request(Method::POST, PLAYER_BY_EMAIL_PATH)
            .json(&EmailBody {
                email: email.as_str(),
            })
            .timeout(PLAYER_BY_EMAIL_TIMEOUT);
        let response = measured(HELTOUR, "player_with_email", request.send()).await?;
        match response.status() {
            StatusCode::NOT_FOUND => Ok(None),
            StatusCode::CONFLICT => Err(FindPlayerError::Ambiguous),
            StatusCode::BAD_REQUEST => Err(FindPlayerError::NotAnEmail),
            _ => Ok(Some(found_player(response).await?)),
        }
    }

    fn chat_account(&self, method: Method, account: &lichess::UserId) -> RequestBuilder {
        self.request(method, &format!("{PLAYERS_PATH}{account}/chat-account/"))
            .timeout(CHAT_ACCOUNT_TIMEOUT)
    }

    fn chat_user_change(
        &self,
        method: Method,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> RequestBuilder {
        self.chat_account(method, account).json(&ChatUserBody {
            chat_user_id: chat_user.0.to_string(),
        })
    }

    pub async fn chat_user_of(
        &self,
        account: &lichess::UserId,
    ) -> Result<Option<LeagueSiteUser>, ChatAccountError> {
        let request = self.chat_account(Method::GET, account);
        let response = measured(HELTOUR, "chat_user_of", request.send()).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let answer: ChatAccountAnswer = response.error_for_status()?.json().await?;
        Ok(answer.chat_user_id)
    }

    pub async fn players_of_chat_user(
        &self,
        chat_user: ChatUserId,
    ) -> Result<Vec<lichess::UserId>, ChatAccountError> {
        let request = self
            .request(
                Method::GET,
                &format!("{PLAYERS_BY_CHAT_USER_PATH}{}/", chat_user.0),
            )
            .timeout(CHAT_ACCOUNT_TIMEOUT);
        let response = measured(HELTOUR, "players_of_chat_user", request.send()).await?;
        let answer: ChatUserPlayersAnswer = response.error_for_status()?.json().await?;
        Ok(answer.players.into_iter().map(|player| player.id).collect())
    }

    pub async fn link_chat_user(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<LeagueSiteUser, ChatAccountError> {
        let request = self.chat_user_change(Method::PUT, account, chat_user);
        let response = measured(HELTOUR, "link_chat_user", request.send()).await?;
        let answer: HeldChatAccountAnswer =
            accepting(response, StatusCode::CONFLICT)?.json().await?;
        Ok(answer.chat_user_id)
    }

    pub async fn unlink_chat_user(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<(), ChatAccountError> {
        let request = self.chat_user_change(Method::DELETE, account, chat_user);
        let response = measured(HELTOUR, "unlink_chat_user", request.send()).await?;
        match response.status() {
            StatusCode::CONFLICT | StatusCode::NOT_FOUND => Ok(()),
            _ => Ok(response.error_for_status().map(drop)?),
        }
    }

    pub async fn update_pairing(&self, update: &PairingUpdate) -> Result<(), UpdatePairingError> {
        (|| self.update_pairing_once(update))
            .retry(self.update_backoff)
            .sleep(tokio::time::sleep)
            .when(UpdatePairingError::may_pass_on_its_own)
            .notify(|error, delay| {
                metrics::pairing_update_retried();
                tracing::warn!(error = %error, error.cause = cause_of(error), league_source = league::MONITORED_SOURCE, league_key = %update.league, white = %update.white, black = %update.black, retry_in_seconds = delay.as_secs_f64(), "could not update the pairing on heltour; retrying");
            })
            .await
    }

    async fn update_pairing_once(&self, update: &PairingUpdate) -> Result<(), UpdatePairingError> {
        let form = UpdatePairingForm {
            league: update.league.as_str(),
            white: update.white.as_str(),
            black: update.black.as_str(),
            game_link: update.game_link.as_str(),
            result: update.result,
            strict: true,
        };
        let request = self
            .request(Method::POST, UPDATE_PAIRING_PATH)
            .form(&form)
            .timeout(self.update_timeout);
        let answer: UpdatePairingAnswer = answer("update_pairing", request).await?;
        answer
            .error
            .map_or(Ok(()), |refusal| Err(UpdatePairingError::Refused(refusal)))
    }

    pub async fn schedule_pairing(
        &self,
        schedule: &PairingSchedule,
    ) -> Result<Pairing, UpdatePairingError> {
        let form = SchedulePairingForm {
            league: schedule.league.as_str(),
            white: schedule.white.as_str(),
            black: schedule.black.as_str(),
            datetime: iso_8601(schedule.at),
        };
        let request = self
            .request(Method::POST, UPDATE_PAIRING_PATH)
            .form(&form)
            .timeout(self.update_timeout);
        match answer("schedule_pairing", request).await? {
            SchedulePairingAnswer::Refused { error } => Err(UpdatePairingError::Refused(error)),
            SchedulePairingAnswer::Scheduled { reversed } => Ok(oriented(schedule, reversed)),
        }
    }
}

fn oriented(schedule: &PairingSchedule, reversed: bool) -> Pairing {
    let (white, black) = if reversed {
        (&schedule.black, &schedule.white)
    } else {
        (&schedule.white, &schedule.black)
    };
    Pairing {
        white: white.clone(),
        black: black.clone(),
        scheduled: Some(schedule.at),
    }
}

fn iso_8601(at: OffsetDateTime) -> String {
    let at = at.to_offset(UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

fn request_may_pass_on_its_own(error: &reqwest::Error) -> bool {
    error.is_timeout()
        || error.is_request()
        || error.is_body()
        || error.status().is_some_and(status_may_pass_on_its_own)
}

fn status_may_pass_on_its_own(status: StatusCode) -> bool {
    status.is_server_error()
        || status == StatusCode::REQUEST_TIMEOUT
        || status == StatusCode::TOO_MANY_REQUESTS
}

async fn send(endpoint: &'static str, request: RequestBuilder) -> reqwest::Result<Response> {
    measured(HELTOUR, endpoint, request.send())
        .await?
        .error_for_status()
}

fn accepting(response: Response, status: StatusCode) -> reqwest::Result<Response> {
    if response.status() == status {
        Ok(response)
    } else {
        response.error_for_status()
    }
}

async fn found_player(response: Response) -> reqwest::Result<lichess::UserId> {
    let player: PlayerAnswer = response.error_for_status()?.json().await?;
    Ok(player.id)
}

async fn answer<T: DeserializeOwned>(
    endpoint: &'static str,
    request: RequestBuilder,
) -> reqwest::Result<T> {
    send(endpoint, request).await?.json().await
}

#[cfg(test)]
mod tests;
