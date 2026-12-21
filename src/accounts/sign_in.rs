use crate::lichess::{self, Authorization, AuthorizationCode, CodeVerifier, OAuthClient};

pub trait SignIn: Clone + Send + Sync + 'static {
    type Error: std::error::Error + Send + Sync + 'static;

    fn authorization(&self, client: &OAuthClient) -> Authorization;

    fn account_signed_in(
        &self,
        client: &OAuthClient,
        code: &AuthorizationCode,
        verifier: &CodeVerifier,
    ) -> impl Future<Output = Result<lichess::UserId, Self::Error>> + Send;
}
