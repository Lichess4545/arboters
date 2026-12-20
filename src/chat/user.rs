use nutype::nutype;

use super::conversation::ChatUserId;

#[nutype(
    sanitize(trim),
    validate(not_empty),
    derive(Debug, Clone, PartialEq, Eq, Deref, Display, Deserialize)
)]
pub struct FullName(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatUser {
    pub id: ChatUserId,
    pub name: FullName,
}
