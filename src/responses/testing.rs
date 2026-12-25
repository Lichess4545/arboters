use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::chat::{MessageId, MessageText};

use super::{Chat, ReadError};

#[derive(Clone, Debug, Default)]
pub struct KnownChat {
    known: Arc<Mutex<Known>>,
}

#[derive(Debug, Default)]
struct Known {
    messages: BTreeMap<MessageId, String>,
}

impl KnownChat {
    pub fn message(&self, id: MessageId, markdown: &str) {
        self.known
            .lock()
            .unwrap()
            .messages
            .insert(id, markdown.to_owned());
    }
}

impl Chat for KnownChat {
    fn read(&self, id: MessageId) -> impl Future<Output = Result<MessageText, ReadError>> + Send {
        let known = self.known.lock().unwrap().messages.get(&id).cloned();
        std::future::ready(known.map(MessageText::new).ok_or(ReadError::Unreadable))
    }
}
