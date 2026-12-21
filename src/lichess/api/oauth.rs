use std::pin::Pin;
use std::time::Duration;

use oauth2::basic::{BasicClient, BasicErrorResponse};
use oauth2::{
    AsyncHttpClient, AuthUrl, CsrfToken, EndpointNotSet, EndpointSet, HttpClientError, HttpRequest,
    HttpResponse, PkceCodeChallenge, PkceCodeVerifier, RedirectUrl, RequestTokenError,
    TokenResponse, TokenUrl,
};
use secrecy::{ExposeSecret, SecretString};

use crate::lichess::{
    AccessToken, Authorization, AuthorizationCode, CodeVerifier, OAuthClient, State,
};
use crate::telemetry::metrics::measured;

use super::{Api, LICHESS};

const OAUTH_PATH: &str = "oauth";
const TOKEN_PATH: &str = "api/token";
const OAUTH_TIMEOUT: Duration = Duration::from_secs(10);

type LichessOAuth =
    BasicClient<EndpointSet, EndpointNotSet, EndpointNotSet, EndpointNotSet, EndpointSet>;

#[derive(Debug, thiserror::Error)]
#[error("Lichess did not trade the authorization code for a token")]
pub struct TokenError(
    #[from] RequestTokenError<HttpClientError<reqwest::Error>, BasicErrorResponse>,
);

impl Api {
    #[must_use]
    pub fn oauth(&self, client: &OAuthClient) -> Authorization {
        let (challenge, verifier) = PkceCodeChallenge::new_random_sha256();
        let (url, state) = self
            .oauth_client(client)
            .authorize_url(CsrfToken::new_random)
            .set_pkce_challenge(challenge)
            .url();
        Authorization {
            url,
            state: State::new(state.into_secret()),
            verifier: CodeVerifier::new(verifier.into_secret()),
        }
    }

    pub async fn token(
        &self,
        client: &OAuthClient,
        code: &AuthorizationCode,
        verifier: &CodeVerifier,
    ) -> Result<AccessToken, TokenError> {
        let token = self
            .oauth_client(client)
            .exchange_code(oauth2::AuthorizationCode::new(code.as_ref().to_owned()))
            .set_pkce_verifier(PkceCodeVerifier::new(verifier.as_ref().to_owned()))
            .request_async(&OAuthHttp(&self.sign_in_http))
            .await?;
        Ok(AccessToken {
            secret: SecretString::from(token.access_token().secret().as_str()),
        })
    }

    #[expect(clippy::expect_used)]
    pub async fn delete_token(&self, token: &AccessToken) -> reqwest::Result<()> {
        let request = self
            .http
            .delete(self.site.join(TOKEN_PATH).expect("constant path"))
            .timeout(OAUTH_TIMEOUT)
            .bearer_auth(token.secret.expose_secret());
        measured(LICHESS, "delete_token", request.send())
            .await?
            .error_for_status()?;
        Ok(())
    }

    #[expect(clippy::expect_used)]
    fn oauth_client(&self, client: &OAuthClient) -> LichessOAuth {
        BasicClient::new(oauth2::ClientId::new(client.id.as_ref().to_owned()))
            .set_auth_uri(AuthUrl::from_url(
                self.site.join(OAUTH_PATH).expect("constant path"),
            ))
            .set_token_uri(TokenUrl::from_url(
                self.site.join(TOKEN_PATH).expect("constant path"),
            ))
            .set_redirect_uri(RedirectUrl::from_url(client.redirect_uri.clone()))
    }
}

#[derive(Debug)]
struct OAuthHttp<'a>(&'a reqwest::Client);

impl<'c> AsyncHttpClient<'c> for OAuthHttp<'_> {
    type Error = HttpClientError<reqwest::Error>;
    type Future = Pin<Box<dyn Future<Output = Result<HttpResponse, Self::Error>> + Send + 'c>>;

    fn call(&'c self, request: HttpRequest) -> Self::Future {
        Box::pin(send(self.0, request))
    }
}

async fn send(
    http: &reqwest::Client,
    request: HttpRequest,
) -> Result<HttpResponse, HttpClientError<reqwest::Error>> {
    let mut request = reqwest::Request::try_from(request).map_err(Box::new)?;
    *request.timeout_mut() = Some(OAUTH_TIMEOUT);
    let response = measured(LICHESS, "token", http.execute(request))
        .await
        .map_err(Box::new)?;
    let mut answer = oauth2::http::Response::builder().status(response.status());
    for (name, value) in response.headers() {
        answer = answer.header(name, value);
    }
    Ok(answer.body(response.bytes().await.map_err(Box::new)?.to_vec())?)
}
