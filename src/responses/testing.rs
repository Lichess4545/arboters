use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::chat::{
    ChannelId, ChannelName, ChannelTopic, ChatUserId, Conversation, DeliveryError, FullName,
    MessageId, MessageText, OutgoingMessage,
};

use super::{BotName, BotStanding, Chat, ReadError, ResponseBots, Tagged};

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

#[derive(Clone, Debug, Default)]
pub struct KnownBots {
    tagged: BTreeMap<ChatUserId, Tagged>,
    named: Vec<(FullName, Tagged)>,
    standing: BTreeMap<BotName, BotStanding>,
    sent: Arc<Mutex<Vec<(BotName, Conversation, String)>>>,
}

impl KnownBots {
    #[must_use]
    pub fn with_tagged(mut self, user: ChatUserId, tagged: Tagged) -> Self {
        self.tagged.insert(user, tagged);
        self
    }

    #[must_use]
    pub fn with_named(mut self, name: &str, tagged: Tagged) -> Self {
        self.named.push((FullName::try_new(name).unwrap(), tagged));
        self
    }

    #[must_use]
    pub fn with_standing(mut self, bot: &str, standing: BotStanding) -> Self {
        self.standing
            .insert(BotName::try_new(bot).unwrap(), standing);
        self
    }

    pub fn sent(&self) -> Vec<(BotName, Conversation, String)> {
        self.sent.lock().unwrap().clone()
    }
}

impl ResponseBots for KnownBots {
    fn tagged(&self, user: ChatUserId) -> Tagged {
        self.tagged.get(&user).cloned().unwrap_or(Tagged::NotABot)
    }

    fn named(&self, name: &FullName) -> Tagged {
        self.named
            .iter()
            .find(|(known, _)| known == name)
            .map_or(Tagged::NotABot, |(_, tagged)| tagged.clone())
    }

    fn signed_in(&self) -> Vec<FullName> {
        self.named
            .iter()
            .filter(|(_, tagged)| matches!(tagged, Tagged::Bot(_)))
            .map(|(name, _)| name.clone())
            .collect()
    }

    fn standing(&self, bot: &BotName) -> BotStanding {
        self.standing
            .get(bot)
            .copied()
            .unwrap_or(BotStanding::NotConfigured)
    }

    fn send_as(
        &self,
        bot: &BotName,
        conversation: &Conversation,
        message: &OutgoingMessage,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send {
        self.sent.lock().unwrap().push((
            bot.clone(),
            conversation.clone(),
            message.markdown().to_owned(),
        ));
        std::future::ready(Ok(()))
    }
}
