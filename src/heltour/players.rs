use crate::accounts::{EmailMatch, Players};
use crate::chat::Email;

use super::{FindPlayerError, Heltour};

impl Players for Heltour {
    type Error = FindPlayerError;

    async fn with_email(&self, email: &Email) -> Result<EmailMatch, FindPlayerError> {
        match self.player_with_email(email).await {
            Ok(Some(player)) => Ok(EmailMatch::One(player)),
            Ok(None) => Ok(EmailMatch::NoOne),
            Err(FindPlayerError::Ambiguous) => Ok(EmailMatch::Several),
            Err(error) => Err(error),
        }
    }
}
