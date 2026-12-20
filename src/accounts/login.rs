use crate::chat::ChatUser;
use crate::lichess;

use super::Slot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub chat_user: ChatUser,
    pub slot: Slot,
    pub verifier: lichess::CodeVerifier,
}
