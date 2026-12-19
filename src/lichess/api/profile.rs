use url::Url;

use crate::lichess::UserId;

use super::Api;

impl Api {
    #[expect(clippy::expect_used)]
    #[must_use]
    pub fn profile(&self, user: &UserId) -> Url {
        self.site
            .join(&format!("@/{user}"))
            .expect("a user id joins the site as a path")
    }
}
