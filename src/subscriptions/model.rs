use std::fmt;

use crate::chat::{ChatUserId, Conversation};
use crate::game_monitor::GameEventKind;
use crate::heltour::{league, team};
use crate::lichess;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SubscriptionId(pub i64);

impl fmt::Display for SubscriptionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Event {
    Started,
    Finished,
    Scheduled,
}

impl From<GameEventKind> for Event {
    fn from(kind: GameEventKind) -> Self {
        match kind {
            GameEventKind::GameStarted => Self::Started,
            GameEventKind::GameFinished => Self::Finished,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SubscriptionSource {
    Player(lichess::UserId),
    Team(team::Name),
    League,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewSubscription {
    pub requester: ChatUserId,
    pub league: league::Tag,
    pub source: SubscriptionSource,
    pub event: Event,
    pub target: Conversation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subscription {
    pub id: SubscriptionId,
    pub requester: ChatUserId,
    pub league: league::Tag,
    pub source: SubscriptionSource,
    pub event: Event,
    pub target: Conversation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Remover {
    Owner { user: ChatUserId, at: Conversation },
    Moderator,
}
