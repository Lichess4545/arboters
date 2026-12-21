const USER_AGENT: &str = concat!(
    env!("CARGO_PKG_NAME"),
    "/",
    env!("CARGO_PKG_VERSION"),
    " (+",
    env!("CARGO_PKG_REPOSITORY"),
    ")"
);

pub fn new() -> reqwest::Result<reqwest::Client> {
    builder().build()
}

pub fn without_redirects() -> reqwest::Result<reqwest::Client> {
    builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
}

#[expect(
    clippy::disallowed_methods,
    reason = "the one place HTTP clients are built: agents/architecture/external-calls.md"
)]
fn builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder().user_agent(USER_AGENT)
}
