use crate::chat::Email;
use crate::lichess;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmailMatch {
    One(lichess::UserId),
    NoOne,
    Several,
}

pub trait Players: Send + Sync + 'static {
    type Error: std::error::Error + Send + Sync + 'static;

    fn with_email(
        &self,
        email: &Email,
    ) -> impl Future<Output = Result<EmailMatch, Self::Error>> + Send;
}
