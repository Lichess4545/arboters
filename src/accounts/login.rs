use super::sign_in;
use crate::chat::ChatUser;

use super::Slot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub chat_user: ChatUser,
    pub slot: Slot,
    pub verifier: sign_in::CodeVerifier,
}
