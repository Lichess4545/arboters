use nutype::nutype;
use url::Url;

/// ```
/// use arboters::lichess::UserId;
///
/// let id = UserId::try_new("MrScribbles").unwrap();
/// assert_eq!(id.as_str(), "mrscribbles");
/// assert_eq!(id, UserId::try_new("mrscribbles").unwrap());
/// ```
#[nutype(
    sanitize(trim, lowercase),
    validate(predicate = is_user_id),
    derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Deref, Display, Deserialize),
)]
pub struct UserId(String);

impl UserId {
    /// ```
    /// use arboters::lichess::UserId;
    /// use url::Url;
    ///
    /// let lichess = Url::parse("https://lichess.org").unwrap();
    /// let alice = UserId::try_new("alice").unwrap();
    /// assert_eq!(alice.profile(&lichess).as_str(), "https://lichess.org/@/alice");
    /// ```
    #[expect(clippy::expect_used)]
    #[must_use]
    pub fn profile(&self, lichess: &Url) -> Url {
        lichess
            .join(&format!("@/{self}"))
            .expect("a user id joins the site as a path")
    }
}

fn is_user_id(candidate: &str) -> bool {
    (2..=30).contains(&candidate.len())
        && candidate
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[cfg(test)]
mod tests;
