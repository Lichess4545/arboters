use crate::chat::ChatUserId;
use crate::game_monitor::League;
use crate::lichess;
use crate::scheduling::PlayersOf;

use super::{Accounts, AccountsError, PostgresAccounts};

impl PlayersOf for PostgresAccounts {
    type Error = AccountsError;

    async fn player(
        &self,
        chat_user: ChatUserId,
        league: &League,
    ) -> Result<Option<lichess::UserId>, AccountsError> {
        let links = self.links(chat_user).await?;
        let rules = self.rules().await?;
        Ok(links.plays(league, &rules).cloned())
    }
}
