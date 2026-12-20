use crate::chat::ChatUser;
use crate::lichess;

use super::NamedLeague;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Login {
    pub chat_user: ChatUser,
    pub league: NamedLeague,
    pub verifier: lichess::CodeVerifier,
}
