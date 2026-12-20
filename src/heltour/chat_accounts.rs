use crate::accounts::ChatAccounts;
use crate::chat::ChatUserId;
use crate::lichess;

use super::{ChatAccountError, Heltour};

impl ChatAccounts for Heltour {
    type Error = ChatAccountError;

    async fn holder(
        &self,
        account: &lichess::UserId,
    ) -> Result<Option<ChatUserId>, ChatAccountError> {
        self.chat_user_of(account).await
    }

    async fn claim(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<ChatUserId, ChatAccountError> {
        self.link_chat_user(account, chat_user).await
    }

    async fn release(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> Result<(), ChatAccountError> {
        self.unlink_chat_user(account, chat_user).await
    }
}
