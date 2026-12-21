use nutype::nutype;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
pub struct ChatUserId(pub u64);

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
