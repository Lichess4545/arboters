use crate::chat::ChatUserId;
use crate::lichess;

pub trait ChatAccounts: Clone + Send + Sync + 'static {
    type Error: std::error::Error + Send + Sync + 'static;

    fn holder(
        &self,
        account: &lichess::UserId,
    ) -> impl Future<Output = Result<Option<ChatUserId>, Self::Error>> + Send;

    fn claim(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> impl Future<Output = Result<ChatUserId, Self::Error>> + Send;

    fn release(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;
}
