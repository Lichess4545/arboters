use kameo::actor::Recipient;

use super::email::Email;
use super::user::ChatUser;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    pub user: ChatUser,
    pub email: Option<Email>,
}

#[derive(Debug)]
pub struct WatchJoins(pub Recipient<Joined>);
