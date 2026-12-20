use nutype::nutype;
use serde::Deserialize;
use time::OffsetDateTime;
use url::Url;

use super::UserId;

// Lichess game ids are 8 characters, and a player's link adds 4 more:
// https://github.com/lichess-org/lila/blob/master/conf/routes
const GAME_ID_LENGTH: usize = 8;
const FULL_ID_LENGTH: usize = 12;
const GAME_PAGES: &str = "game";
const NOT_IN_LINKS: [char; 8] = ['<', '>', '(', ')', '[', ']', '|', '"'];

/// ```
/// use arboters::lichess::GameId;
/// use url::Url;
///
/// let lichess = Url::parse("https://lichess.org").unwrap();
/// assert_eq!(GameId::new("abcd1234").link(&lichess).as_str(), "https://lichess.org/game/abcd1234");
///
/// let local = Url::parse("http://localhost:9663/").unwrap();
/// assert_eq!(GameId::new("abcd1234").link(&local).as_str(), "http://localhost:9663/game/abcd1234");
/// ```
#[nutype(derive(Debug, Clone, PartialEq, Eq, Hash, Deref, Display, Deserialize))]
pub struct GameId(String);

impl GameId {
    // Lichess moved game pages from /<id> to /game/<id> in October 2026; bare links now 301 there.
    // https://github.com/lichess-org/lila/commit/3c70aa350c3a06a7522f43f95db65d8445d89ca7
    #[must_use]
    pub fn link(&self, lichess: &Url) -> Url {
        let mut link = lichess.clone();
        link.set_path(&format!(
            "{}/game/{self}",
            lichess.path().trim_end_matches('/')
        ));
        link
    }

    /// ```
    /// use arboters::lichess::GameId;
    /// use url::Url;
    ///
    /// let lichess = Url::parse("https://lichess.org").unwrap();
    /// let found = GameId::first_linked_in("gg <https://lichess.org/game/abcd1234/black#32>", &lichess);
    /// assert_eq!(found, Some(GameId::new("abcd1234")));
    /// assert_eq!(GameId::first_linked_in("https://example.org/abcd1234", &lichess), None);
    /// ```
    #[must_use]
    pub fn first_linked_in(text: &str, lichess: &Url) -> Option<Self> {
        text.split(|c: char| c.is_whitespace() || NOT_IN_LINKS.contains(&c))
            .filter_map(|word| Url::parse(word).ok())
            .find_map(|link| Self::linked_by(&link, lichess))
    }

    fn linked_by(link: &Url, lichess: &Url) -> Option<Self> {
        if link.host_str() != lichess.host_str() || link.port() != lichess.port() {
            return None;
        }
        let mut path = link.path_segments()?.filter(|segment| !segment.is_empty());
        let id = match path.next()? {
            GAME_PAGES => path.next()?,
            id => id,
        };
        let is_id = [GAME_ID_LENGTH, FULL_ID_LENGTH].contains(&id.len())
            && id.chars().all(|c| c.is_ascii_alphanumeric());
        is_id.then(|| Self::new(id.get(..GAME_ID_LENGTH).unwrap_or(id)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    White,
    Black,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub user_id: UserId,
    // Lichess game ratings are integers (lila `rating: Option[IntRating]`, an opaque Int):
    // https://github.com/lichess-org/lila/blob/898ad2cdee0aa803d7959d83868efc00097a648b/modules/core/src/main/game/Player.scala#L21
    pub rating: Option<u16>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Speed {
    UltraBullet,
    Bullet,
    Blitz,
    Rapid,
    Classical,
    Correspondence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Variant {
    Standard,
    Chess960,
    Crazyhouse,
    Antichess,
    Atomic,
    Horde,
    KingOfTheHill,
    RacingKings,
    ThreeCheck,
    FromPosition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) enum StatusName {
    Created,
    Started,
    Aborted,
    Mate,
    Resign,
    Stalemate,
    Timeout,
    Draw,
    Outoftime,
    Cheat,
    NoStart,
    UnknownFinish,
    InsufficientMaterialClaim,
    VariantEnd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GameStatus {
    Created,
    Started,
    Aborted,
    Mate { winner: Color },
    Resign { winner: Color },
    Stalemate,
    Timeout { winner: Option<Color> },
    Draw,
    Outoftime { winner: Option<Color> },
    Cheat { winner: Color },
    NoStart { winner: Color },
    UnknownFinish { winner: Option<Color> },
    InsufficientMaterialClaim,
    VariantEnd { winner: Color },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("lichess never ends a game as {status:?} with winner {winner:?}")]
pub(super) struct ImpossibleStatus {
    status: StatusName,
    winner: Option<Color>,
}

impl GameStatus {
    pub(super) const fn new(
        status: StatusName,
        winner: Option<Color>,
    ) -> Result<Self, ImpossibleStatus> {
        match (status, winner) {
            (StatusName::Created, None) => Ok(Self::Created),
            (StatusName::Started, None) => Ok(Self::Started),
            (StatusName::Aborted, None) => Ok(Self::Aborted),
            (StatusName::Stalemate, None) => Ok(Self::Stalemate),
            (StatusName::Draw, None) => Ok(Self::Draw),
            (StatusName::InsufficientMaterialClaim, None) => Ok(Self::InsufficientMaterialClaim),
            (StatusName::Mate, Some(winner)) => Ok(Self::Mate { winner }),
            (StatusName::Resign, Some(winner)) => Ok(Self::Resign { winner }),
            (StatusName::Cheat, Some(winner)) => Ok(Self::Cheat { winner }),
            (StatusName::NoStart, Some(winner)) => Ok(Self::NoStart { winner }),
            (StatusName::VariantEnd, Some(winner)) => Ok(Self::VariantEnd { winner }),
            (StatusName::Timeout, winner) => Ok(Self::Timeout { winner }),
            (StatusName::Outoftime, winner) => Ok(Self::Outoftime { winner }),
            (StatusName::UnknownFinish, winner) => Ok(Self::UnknownFinish { winner }),
            (status, winner) => Err(ImpossibleStatus { status, winner }),
        }
    }

    /// ```
    /// use arboters::lichess::{Color, GameStatus};
    ///
    /// assert!(!GameStatus::Started.has_ended());
    /// assert!(GameStatus::Aborted.has_ended());
    /// assert!(GameStatus::Mate { winner: Color::White }.has_ended());
    /// ```
    #[must_use]
    pub const fn has_ended(self) -> bool {
        !matches!(self, Self::Created | Self::Started)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
pub struct Clock {
    #[serde(rename = "initial")]
    pub initial_seconds: u32,
    #[serde(rename = "increment")]
    pub increment_seconds: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    pub id: GameId,
    pub white: Player,
    pub black: Player,
    pub speed: Speed,
    pub rated: bool,
    pub variant: Variant,
    pub clock: Option<Clock>,
    pub created_at: Option<OffsetDateTime>,
}

impl Game {
    #[must_use]
    pub const fn user_ids(&self) -> [&UserId; 2] {
        [&self.white.user_id, &self.black.user_id]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameState {
    pub game: Game,
    pub status: GameStatus,
}

#[cfg(test)]
mod tests;
