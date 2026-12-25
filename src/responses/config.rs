use std::time::Duration;

use serde::Deserialize;

use crate::chat::TopicName;

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    #[serde(with = "humantime_serde")]
    pub cooldown: Duration,
    pub log_topic: TopicName,
}

impl Default for Config {
    #[expect(clippy::expect_used)]
    fn default() -> Self {
        Self {
            cooldown: Duration::from_secs(5),
            log_topic: TopicName::try_new("chessters - log").expect("static topic name is valid"),
        }
    }
}
