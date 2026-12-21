use std::time::Duration;

use secrecy::SecretString;
use serde::Deserialize;
use url::Url;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub base_url: Url,
    pub token: SecretString,
    #[serde(default = "update_timeout", with = "humantime_serde")]
    pub update_timeout: Duration,
    #[serde(default = "update_retries")]
    pub update_retries: usize,
    #[serde(default = "update_initial_backoff", with = "humantime_serde")]
    pub update_initial_backoff: Duration,
}

const fn update_timeout() -> Duration {
    Duration::from_secs(30)
}

const fn update_retries() -> usize {
    5
}

const fn update_initial_backoff() -> Duration {
    Duration::from_secs(1)
}
