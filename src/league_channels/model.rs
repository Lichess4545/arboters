use std::fmt;

use crate::chat::{ChannelName, ChatUserId, TopicName};
use crate::game_monitor::League;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RegistrationId(pub i64);

impl fmt::Display for RegistrationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Intent {
    Games,
    Scheduling,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    Channel(ChannelName),
    Topic {
        channel: ChannelName,
        topic: TopicName,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewRegistration {
    pub league: League,
    pub intent: Intent,
    pub place: Place,
    pub registered_by: ChatUserId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registration {
    pub id: RegistrationId,
    pub league: League,
    pub intent: Intent,
    pub place: Place,
}

impl Registration {
    pub fn nearest(registered: Vec<Self>) -> Vec<League> {
        let topic_registered = registered.iter().any(Self::is_for_topic);
        registered
            .into_iter()
            .filter(|registration| registration.is_for_topic() == topic_registered)
            .map(|registration| registration.league)
            .collect()
    }

    const fn is_for_topic(&self) -> bool {
        matches!(self.place, Place::Topic { .. })
    }
}
