use std::collections::HashMap;

use reqwest::header::CONTENT_TYPE;
use secrecy::ExposeSecret;
use serde::Deserialize;

use crate::health::{Check, Failure};
use crate::lichess::UserId;

use super::Lichess;

const TOKEN_TEST_PATH: &str = "api/token/test";

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TokenInfo {
    user_id: UserId,
}

impl Check<UserId> for Lichess {
    async fn check(&self) -> Result<UserId, Failure> {
        self.token_test()
            .await
            .map_err(failure_of)?
            .into_values()
            .flatten()
            .next()
            .map(|info| info.user_id)
            .ok_or_else(|| {
                Failure::needs_a_person(anyhow::anyhow!("lichess reports the token invalid"))
            })
    }
}

impl Lichess {
    #[expect(clippy::expect_used)]
    async fn token_test(&self) -> reqwest::Result<HashMap<String, Option<TokenInfo>>> {
        let Some(token) = &self.token else {
            return Ok(HashMap::new());
        };
        self.http
            .post(self.site.join(TOKEN_TEST_PATH).expect("constant path"))
            .header(CONTENT_TYPE, "text/plain")
            .body(token.expose_secret().to_owned())
            .send()
            .await?
            .error_for_status()?
            .json()
            .await
    }
}

fn failure_of(error: reqwest::Error) -> Failure {
    error.status().map_or_else(
        || Failure::recoverable(error),
        |status| Failure::refused(status, anyhow::anyhow!("answered {status}")),
    )
}
