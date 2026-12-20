use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use nutype::nutype;
use rand::RngCore;
use url::Url;

use crate::chat::ChatUser;

use super::{Accounts, AccountsError, PublicUrl};

const TOKEN_BYTES: usize = 32;
const PAGES_PATH: &str = "accounts/";

#[nutype(derive(Debug, Clone, PartialEq, Eq, AsRef, Display, Deserialize))]
pub struct PageToken(String);

impl PageToken {
    #[must_use]
    pub fn generate() -> Self {
        let mut bytes = [0; TOKEN_BYTES];
        rand::rng().fill_bytes(&mut bytes);
        Self::new(URL_SAFE_NO_PAD.encode(bytes))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageLink {
    pub url: Url,
    pub lifetime: Duration,
}

impl PageLink {
    #[must_use]
    pub fn expiry(&self) -> String {
        humantime::format_duration(self.lifetime).to_string()
    }
}

#[derive(Clone, Debug)]
pub struct PageLinks<A> {
    accounts: A,
    public_url: PublicUrl,
    lifetime: Duration,
}

impl<A: Accounts> PageLinks<A> {
    #[must_use]
    pub const fn new(accounts: A, public_url: PublicUrl, lifetime: Duration) -> Self {
        Self {
            accounts,
            public_url,
            lifetime,
        }
    }

    pub async fn new_link(&self, owner: &ChatUser) -> Result<PageLink, AccountsError> {
        let token = PageToken::generate();
        self.accounts
            .open_page(owner, &token, self.lifetime)
            .await?;
        Ok(PageLink {
            url: self.url(&token),
            lifetime: self.lifetime,
        })
    }

    #[must_use]
    pub fn url(&self, token: &PageToken) -> Url {
        self.public_url.join(&format!("{PAGES_PATH}{token}"))
    }
}

#[cfg(test)]
mod tests;
