use kameo::error::SendError;

use crate::chat::{ChatUserId, WatchJoinAnnouncements};

pub mod metrics;
mod postgres;
mod reactor;
mod sign_up;

pub use postgres::PostgresSignUps;
pub use reactor::Reactor;
pub use sign_up::{Linking, SignUp};

#[derive(Debug, thiserror::Error)]
#[error("sign-ups query failed")]
pub struct SignUpsError(#[from] sqlx::Error);

pub trait SignUps: Send + Sync + 'static {
    fn sign_up(
        &self,
        user: ChatUserId,
    ) -> impl Future<Output = Result<SignUp, SignUpsError>> + Send;

    fn save(
        &self,
        user: ChatUserId,
        sign_up: SignUp,
    ) -> impl Future<Output = Result<(), SignUpsError>> + Send;
}

#[derive(Debug, thiserror::Error)]
#[error("the sign-up reactor could not watch the inbox for join announcements")]
pub struct InboxUnavailable(#[from] SendError<WatchJoinAnnouncements>);
