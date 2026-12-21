use nutype::nutype;
use url::Url;

use crate::lichess;

#[nutype(
    sanitize(trim),
    validate(not_empty),
    derive(Debug, Clone, PartialEq, Eq, AsRef, Deserialize)
)]
pub struct ClientId(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OAuthClient {
    pub id: ClientId,
    pub redirect_uri: Url,
}

#[nutype(derive(Debug, Clone, PartialEq, Eq, AsRef))]
pub struct CodeVerifier(String);

#[nutype(derive(Debug, Clone, PartialEq, Eq, AsRef, Deserialize))]
pub struct State(String);

#[nutype(derive(Debug, Clone, PartialEq, Eq, AsRef, Deserialize))]
pub struct AuthorizationCode(String);

#[derive(Debug)]
pub struct Authorization {
    pub url: Url,
    pub state: State,
    pub verifier: CodeVerifier,
}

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
