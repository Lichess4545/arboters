use serde::Deserialize;

use crate::lichess::{Color, GameStatus};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("lichess never ends a game as {status:?} with winner {winner:?}")]
pub(super) struct ImpossibleStatus {
    status: StatusName,
    winner: Option<Color>,
}

impl StatusName {
    pub(super) const fn with_winner(
        self,
        winner: Option<Color>,
    ) -> Result<GameStatus, ImpossibleStatus> {
        match (self, winner) {
            (Self::Created, None) => Ok(GameStatus::Created),
            (Self::Started, None) => Ok(GameStatus::Started),
            (Self::Aborted, None) => Ok(GameStatus::Aborted),
            (Self::Stalemate, None) => Ok(GameStatus::Stalemate),
            (Self::Draw, None) => Ok(GameStatus::Draw),
            (Self::InsufficientMaterialClaim, None) => Ok(GameStatus::InsufficientMaterialClaim),
            (Self::Mate, Some(winner)) => Ok(GameStatus::Mate { winner }),
            (Self::Resign, Some(winner)) => Ok(GameStatus::Resign { winner }),
            (Self::Cheat, Some(winner)) => Ok(GameStatus::Cheat { winner }),
            (Self::NoStart, Some(winner)) => Ok(GameStatus::NoStart { winner }),
            (Self::VariantEnd, Some(winner)) => Ok(GameStatus::VariantEnd { winner }),
            (Self::Timeout, winner) => Ok(GameStatus::Timeout { winner }),
            (Self::Outoftime, winner) => Ok(GameStatus::Outoftime { winner }),
            (Self::UnknownFinish, winner) => Ok(GameStatus::UnknownFinish { winner }),
            (status, winner) => Err(ImpossibleStatus { status, winner }),
        }
    }
}

#[cfg(test)]
mod tests;
