use crate::accounts::SignIn;
use crate::accounts::sign_in::{Authorization, AuthorizationCode, CodeVerifier, OAuthClient};
use crate::lichess::UserId;
use crate::telemetry::cause_of;

use super::{Lichess, TokenError};

#[derive(Debug, thiserror::Error)]
pub enum SignInError {
    #[error(transparent)]
    Token(#[from] TokenError),
    #[error("Lichess did not tell which account the token belongs to")]
    Account(#[from] reqwest::Error),
}

impl SignIn for Lichess {
    type Error = SignInError;

    fn authorization(&self, client: &OAuthClient) -> Authorization {
        self.oauth(client)
    }

    async fn account_signed_in(
        &self,
        client: &OAuthClient,
        code: &AuthorizationCode,
        verifier: &CodeVerifier,
    ) -> Result<UserId, SignInError> {
        let token = self.token(client, code, verifier).await?;
        let account = self.account(&token).await;
        if let Err(error) = self.delete_token(&token).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), "could not revoke the Lichess token of a user who signed in");
        }
        Ok(account?.id)
    }
}
