use std::time::Duration;

use crate::chat::MessageId;

use super::{Confirm, Proposal, Replied};

#[derive(Debug, thiserror::Error)]
#[error("confirmations query failed")]
pub struct ConfirmationsError(#[from] sqlx::Error);

pub trait Confirmations: Send + Sync + 'static {
    fn propose(
        &self,
        replied: &Replied,
        lifetime: Duration,
    ) -> impl Future<Output = Result<(), ConfirmationsError>> + Send;

    fn withdraw(
        &self,
        reply: MessageId,
    ) -> impl Future<Output = Result<(), ConfirmationsError>> + Send;

    fn take(
        &self,
        confirm: Confirm,
    ) -> impl Future<Output = Result<Option<Vec<Proposal>>, ConfirmationsError>> + Send;
}
