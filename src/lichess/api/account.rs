use std::time::Duration;

use secrecy::ExposeSecret;

use crate::lichess::{AccessToken, Account};

use super::Api;

const ACCOUNT_PATH: &str = "api/account";
const ACCOUNT_TIMEOUT: Duration = Duration::from_secs(10);

impl Api {
    #[expect(clippy::expect_used)]
    pub async fn account(&self, token: &AccessToken) -> reqwest::Result<Account> {
        self.http
            .get(self.site.join(ACCOUNT_PATH).expect("constant path"))
            .timeout(ACCOUNT_TIMEOUT)
            .bearer_auth(token.secret.expose_secret())
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
    }
}
