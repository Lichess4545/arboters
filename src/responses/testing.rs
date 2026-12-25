use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::chat::{ChannelId, ChannelName, ChannelTopic, MessageId, MessageText};

use super::{Chat, ReadError};

#[derive(Clone, Debug, Default)]
pub struct KnownChat {
    known: Arc<Mutex<Known>>,
}

#[derive(Debug, Default)]
struct Known {
    messages: BTreeMap<MessageId, String>,
    topics: BTreeMap<(ChannelId, String), Vec<String>>,
    channels: BTreeMap<String, ChannelId>,
    subscribed: Vec<ChannelId>,
}

impl KnownChat {
    pub fn message(&self, id: MessageId, markdown: &str) {
        self.known
            .lock()
            .unwrap()
            .messages
            .insert(id, markdown.to_owned());
    }

    pub fn topic(&self, channel: ChannelId, name: &str, messages: &[&str]) {
        self.known.lock().unwrap().topics.insert(
            (channel, name.to_lowercase()),
            messages.iter().map(|&message| message.to_owned()).collect(),
        );
    }

    pub fn channel(&self, name: &str, id: ChannelId) {
        self.known
            .lock()
            .unwrap()
            .channels
            .insert(name.to_owned(), id);
    }

    pub fn subscribed(&self) -> Vec<ChannelId> {
        self.known.lock().unwrap().subscribed.clone()
    }

    fn name_of(&self, id: ChannelId) -> Option<ChannelName> {
        self.known
            .lock()
            .unwrap()
            .channels
            .iter()
            .find_map(|(name, channel)| {
                (*channel == id).then(|| ChannelName::try_new(name).unwrap())
            })
    }
}

impl Chat for KnownChat {
    fn read(&self, id: MessageId) -> impl Future<Output = Result<MessageText, ReadError>> + Send {
        let known = self.known.lock().unwrap().messages.get(&id).cloned();
        std::future::ready(known.map(MessageText::new).ok_or(ReadError::Unreadable))
    }

    fn read_topic(
        &self,
        topic: &ChannelTopic,
    ) -> impl Future<Output = Result<Vec<MessageText>, ReadError>> + Send {
        let known = self
            .known
            .lock()
            .unwrap()
            .topics
            .get(&(topic.channel, topic.name.to_lowercase()))
            .cloned()
            .unwrap_or_default();
        std::future::ready(Ok(known.into_iter().map(MessageText::new).collect()))
    }

    fn join_named(
        &self,
        name: &ChannelName,
    ) -> impl Future<Output = Result<ChannelId, ReadError>> + Send {
        let joined = {
            let mut known = self.known.lock().unwrap();
            let joined = known.channels.get(name.as_str()).copied();
            known.subscribed.extend(joined);
            joined
        };
        std::future::ready(joined.ok_or(ReadError::Unreadable))
    }

    fn join(&self, channel: ChannelId) -> impl Future<Output = Result<(), ReadError>> + Send {
        let joined = self.name_of(channel).is_some();
        if joined {
            self.known.lock().unwrap().subscribed.push(channel);
        }
        std::future::ready(if joined {
            Ok(())
        } else {
            Err(ReadError::Unreadable)
        })
    }

    fn channel_name(
        &self,
        channel: ChannelId,
    ) -> impl Future<Output = Result<ChannelName, ReadError>> + Send {
        std::future::ready(self.name_of(channel).ok_or(ReadError::Unreadable))
    }
}
