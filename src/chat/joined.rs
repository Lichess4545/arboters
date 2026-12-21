use kameo::actor::Recipient;

use super::conversation::ChatUserId;
use super::email::Email;
use super::message::MessageId;
use super::user::ChatUser;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joined {
    pub user: ChatUser,
    pub email: Option<Email>,
}

#[derive(Debug)]
pub struct WatchJoins(pub Recipient<Joined>);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JoinAnnounced {
    pub user: ChatUserId,
    pub announcement: MessageId,
}

#[derive(Debug)]
pub struct WatchJoinAnnouncements(pub Recipient<JoinAnnounced>);
