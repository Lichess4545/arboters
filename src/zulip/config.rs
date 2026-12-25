use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use nutype::nutype;
use secrecy::SecretString;
use serde::Deserialize;
use url::Url;

use crate::responses::BotName;

#[nutype(
    validate(predicate = is_email),
    derive(Debug, Clone, PartialEq, Eq, Deref, Deserialize)
)]
pub struct BotEmail(String);

fn is_email(candidate: &str) -> bool {
    candidate
        .split_once('@')
        .is_some_and(|(local, domain)| !local.is_empty() && !domain.is_empty())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub site: Url,
    pub email: BotEmail,
    pub api_key: SecretString,
    #[serde(default)]
    pub inbox: InboxConfig,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct InboxConfig {
    #[serde(with = "humantime_serde")]
    pub initial_backoff: Duration,
    #[serde(with = "humantime_serde")]
    pub max_backoff: Duration,
}

impl Default for InboxConfig {
    fn default() -> Self {
        Self {
            initial_backoff: Duration::from_secs(1),
            max_backoff: Duration::from_mins(1),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(try_from = "BTreeMap<String, Account>")]
pub struct ResponseBotsConfig {
    pub(super) accounts: BTreeMap<BotName, Account>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Account {
    pub(super) email: BotEmail,
    pub(super) api_key: SecretString,
}

impl TryFrom<BTreeMap<String, Account>> for ResponseBotsConfig {
    type Error = String;

    fn try_from(named: BTreeMap<String, Account>) -> Result<Self, Self::Error> {
        let mut emails = BTreeSet::new();
        let mut accounts = BTreeMap::new();
        for (name, account) in named {
            let Ok(bot) = BotName::try_new(name.as_str()) else {
                return Err(format!(
                    "response bot name `{name}` must be lowercase letters, digits and dashes"
                ));
            };
            if !emails.insert(account.email.as_str().to_owned()) {
                return Err(format!(
                    "response bot `{name}` has the email of another response bot"
                ));
            }
            accounts.insert(bot, account);
        }
        Ok(Self { accounts })
    }
}
