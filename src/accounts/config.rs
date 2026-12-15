use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use nutype::nutype;
use serde::Deserialize;
use url::{Host, Url};

use crate::lichess;

/// ```
/// use arboters::accounts::PublicUrl;
/// use url::Url;
///
/// let public_url = |url| PublicUrl::try_new(Url::parse(url).unwrap());
///
/// let public = public_url("https://arboters.example.com/bot").unwrap();
/// assert_eq!(public.join("accounts/t").as_str(), "https://arboters.example.com/bot/accounts/t");
/// assert!(public_url("http://localhost:8081").is_ok());
/// assert!(public_url("http://127.0.0.1:8081/").is_ok());
/// assert!(public_url("http://arboters.example.com/").is_err());
/// ```
#[nutype(
    sanitize(with = with_trailing_slash),
    validate(predicate = is_secure_or_local),
    derive(Debug, Clone, PartialEq, Eq, AsRef, Deserialize)
)]
pub struct PublicUrl(Url);

fn with_trailing_slash(mut url: Url) -> Url {
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    url
}

fn is_secure_or_local(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => is_local(url),
        _ => false,
    }
}

fn is_local(url: &Url) -> bool {
    match url.host() {
        Some(Host::Domain(domain)) => domain == "localhost",
        Some(Host::Ipv4(address)) => address.is_loopback(),
        Some(Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

impl PublicUrl {
    #[expect(clippy::expect_used)]
    #[must_use]
    pub fn join(&self, path: &str) -> Url {
        self.as_ref()
            .join(path)
            .expect("an http url ending in a slash joins a relative path")
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub public_url: PublicUrl,
    pub lichess_client_id: lichess::ClientId,
    #[serde(default = "default_link_lifetime", with = "humantime_serde")]
    pub link_lifetime: Duration,
    #[serde(default = "default_host")]
    pub host: IpAddr,
    #[serde(default = "default_port")]
    pub port: u16,
}

impl Config {
    #[must_use]
    pub const fn address(&self) -> SocketAddr {
        SocketAddr::new(self.host, self.port)
    }
}

const fn default_link_lifetime() -> Duration {
    Duration::from_mins(15)
}

const fn default_host() -> IpAddr {
    IpAddr::V4(Ipv4Addr::LOCALHOST)
}

const fn default_port() -> u16 {
    8081
}
