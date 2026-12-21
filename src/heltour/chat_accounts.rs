use crate::accounts::{ChatAccounts, Holder, LeagueSiteUser};
use crate::chat::ChatUserId;
use crate::lichess;

use super::{ChatAccountError, Heltour};

// https://api.slack.com/enterprise-grid
const SLACK_USER_ID_PREFIXES: [char; 2] = ['U', 'W'];

fn is_zulip_user_id(id: &str) -> bool {
    !id.is_empty() && id.chars().all(|c| c.is_ascii_digit())
}

fn is_slack_user_id(id: &str) -> bool {
    id.strip_prefix(SLACK_USER_ID_PREFIXES).is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    })
}

fn holder(held: Option<LeagueSiteUser>, chat_user: ChatUserId) -> Holder {
    let Some(held) = held else {
        return Holder::Nobody;
    };
    let id = held.as_ref();
    if id == chat_user.0.to_string() {
        Holder::ThisChatUser
    } else if is_zulip_user_id(id) {
        Holder::AnotherChatUser(held)
    } else if is_slack_user_id(id) {
        Holder::OldSlackAccount(held)
    } else {
        tracing::warn!(league_site_user = %held, "heltour links a player to a chat user id that is neither a Zulip nor a Slack user id");
        Holder::AnotherChatUser(held)
    }
}

impl ChatAccounts for Heltour {
    type Error = ChatAccountError;

    async fn holder(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<Holder, ChatAccountError> {
        Ok(holder(self.chat_user_of(account).await?, chat_user))
    }

    async fn claim(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<Holder, ChatAccountError> {
        let held = self.link_chat_user(account, chat_user).await?;
        Ok(holder(Some(held), chat_user))
    }

    async fn release(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<(), ChatAccountError> {
        self.unlink_chat_user(account, chat_user).await
    }

    async fn linked_to(
        &self,
        chat_user: ChatUserId,
    ) -> Result<Vec<lichess::UserId>, ChatAccountError> {
        self.players_of_chat_user(chat_user).await
    }
}

#[cfg(test)]
mod tests;
