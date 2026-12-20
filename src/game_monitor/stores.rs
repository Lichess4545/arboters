mod fixtures;
mod published_events;
mod rechecks;

pub use fixtures::{FixturesStore, PostgresFixturesStore};
pub use published_events::{PostgresPublishedEventsStore, PublishedEventsStore, Recorded};
pub use rechecks::{PostgresRecheckStore, RecheckStore};

#[derive(Debug, thiserror::Error)]
#[error("store query failed")]
pub struct StoreError(#[from] sqlx::Error);
