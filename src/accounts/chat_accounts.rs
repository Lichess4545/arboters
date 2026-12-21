use nutype::nutype;

use crate::chat::ChatUserId;
use crate::lichess;

#[nutype(
    sanitize(trim),
    validate(not_empty),
    derive(Debug, Clone, PartialEq, Eq, AsRef, Display, Deserialize)
)]
pub struct LeagueSiteUser(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holder {
    Nobody,
    ThisChatUser,
    AnotherChatUser(LeagueSiteUser),
    OldSlackAccount(LeagueSiteUser),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeagueSiteStatus {
    Linked,
    HeldByAnother,
    OldSlackAccount,
    Unchecked,
}

pub trait ChatAccounts: Clone + Send + Sync + 'static {
    type Error: std::error::Error + Send + Sync + 'static;

    fn holder(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> impl Future<Output = Result<Holder, Self::Error>> + Send;

    fn claim(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> impl Future<Output = Result<Holder, Self::Error>> + Send;

    fn release(
        &self,
        account: &lichess::UserId,
        chat_user: ChatUserId,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    fn linked_to(
        &self,
        chat_user: ChatUserId,
    ) -> impl Future<Output = Result<Vec<lichess::UserId>, Self::Error>> + Send;
}
