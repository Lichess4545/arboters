use crate::health::{Check, Failure};

use super::Heltour;

impl Check for Heltour {
    async fn check(&self) -> Result<(), Failure> {
        self.test_token().await.map_err(failure_of)
    }
}

fn failure_of(error: reqwest::Error) -> Failure {
    error.status().map_or_else(
        || Failure::recoverable(error),
        |status| Failure::refused(status, anyhow::anyhow!("answered {status}")),
    )
}
