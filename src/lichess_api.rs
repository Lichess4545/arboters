mod account;
mod game_export;
mod games;
mod oauth;
mod profile;
mod status;
mod stream;
mod token;

use reqwest::RequestBuilder;
use secrecy::{ExposeSecret, SecretString};
use url::Url;

pub use account::Account;
pub use game_export::GameExportError;
pub use games::{GamesUserError, GamesUserQuery};
pub use oauth::{AccessToken, TokenError};
pub use stream::{FeedError, FeedEvent, GameFeed};
pub use token::TokenInfo;

#[derive(Clone, Debug)]
pub struct Lichess {
    http: reqwest::Client,
    sign_in_http: reqwest::Client,
    site: Url,
    token: Option<SecretString>,
}

impl Lichess {
    #[must_use]
    pub fn new(
        http: reqwest::Client,
        sign_in_http: reqwest::Client,
        site: &Url,
        token: Option<SecretString>,
    ) -> Self {
        Self {
            http,
            sign_in_http,
            site: site.clone(),
            token,
        }
    }

    fn authorized(&self, request: RequestBuilder) -> RequestBuilder {
        match &self.token {
            Some(token) => request.bearer_auth(token.expose_secret()),
            None => request,
        }
    }
}

#[cfg(test)]
mod tests;
