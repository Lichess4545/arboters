pub mod metrics;

use std::error::Error;
use std::fmt;

use tracing::field::{DisplayValue, display};

#[derive(Clone, Copy, Debug)]
pub struct Causes<'a>(&'a (dyn Error + 'static));

impl fmt::Display for Causes<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)?;
        for cause in std::iter::successors(self.0.source(), |&cause| cause.source()) {
            write!(formatter, ": {cause}")?;
        }
        Ok(())
    }
}

/// ```
/// use arboters::telemetry::cause_of;
///
/// #[derive(Debug, thiserror::Error)]
/// #[error("could not read from heltour")]
/// struct ReadError(#[source] std::io::Error);
///
/// let refused = std::io::Error::other("connection refused");
/// let cause = cause_of(&ReadError(refused)).map(|cause| cause.to_string());
/// assert_eq!(cause.as_deref(), Some("connection refused"));
/// assert!(cause_of(&std::io::Error::other("timed out")).is_none());
/// ```
#[must_use]
pub fn cause_of<'a>(error: &'a (dyn Error + 'static)) -> Option<DisplayValue<Causes<'a>>> {
    error.source().map(|cause| display(Causes(cause)))
}

/// ```
/// use arboters::telemetry::listed;
///
/// assert_eq!(listed(["heltour/lonewolf", "heltour/team4545"]), "heltour/lonewolf, heltour/team4545");
/// assert_eq!(listed(Vec::<u8>::new()), "");
/// ```
#[must_use]
pub fn listed<T: fmt::Display>(items: impl IntoIterator<Item = T>) -> String {
    items
        .into_iter()
        .map(|item| item.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

/// ```
/// use arboters::telemetry::actor_name;
///
/// struct Notifier<M>(M);
///
/// assert_eq!(actor_name::<Notifier<String>>(), "Notifier");
/// ```
#[must_use]
pub fn actor_name<A: ?Sized>() -> &'static str {
    let name = std::any::type_name::<A>();
    let path = name.split_once('<').map_or(name, |(path, _)| path);
    path.rsplit_once("::").map_or(path, |(_, name)| name)
}
