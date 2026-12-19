use nutype::nutype;
use secrecy::SecretString;
use serde::Deserialize;
use url::Url;

use super::UserId;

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

#[derive(Debug)]
pub struct AccessToken {
    pub(super) secret: SecretString,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Account {
    pub id: UserId,
}
