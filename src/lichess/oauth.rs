use nutype::nutype;
use url::Url;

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
