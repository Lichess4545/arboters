use kameo::actor::Recipient;

use super::conversation::ChannelTopic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopicMoved {
    pub from: ChannelTopic,
    pub to: ChannelTopic,
}

#[derive(Debug)]
pub struct WatchTopicMoves(pub Recipient<TopicMoved>);
