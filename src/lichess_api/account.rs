use std::time::Duration;

use secrecy::ExposeSecret;
use serde::Deserialize;

use crate::lichess::UserId;

use super::{AccessToken, Lichess};

const ACCOUNT_PATH: &str = "api/account";
const ACCOUNT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(super) struct Account {
    pub(super) id: UserId,
}

impl Lichess {
    #[expect(clippy::expect_used)]
    pub(super) async fn account(&self, token: &AccessToken) -> reqwest::Result<Account> {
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
