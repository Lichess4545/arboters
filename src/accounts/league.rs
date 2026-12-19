use std::fmt;
use std::sync::Arc;

use nutype::nutype;

use crate::game_monitor::League;
use crate::lichess;

#[nutype(
    sanitize(trim),
    validate(not_empty),
    derive(Debug, Clone, PartialEq, Eq, Deref, Display)
)]
pub struct LeagueName(String);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NamedLeague {
    pub league: League,
    pub name: LeagueName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LeagueAccount {
    pub name: LeagueName,
    pub account: lichess::UserId,
}

#[derive(Clone)]
pub struct OpenLeagues(Arc<dyn Fn() -> Vec<NamedLeague> + Send + Sync>);

impl OpenLeagues {
    pub fn new(open: impl Fn() -> Vec<NamedLeague> + Send + Sync + 'static) -> Self {
        Self(Arc::new(open))
    }

    #[must_use]
    pub fn now(&self) -> Vec<NamedLeague> {
        (self.0)()
    }
}

impl fmt::Debug for OpenLeagues {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("OpenLeagues")
            .field(&self.now())
            .finish()
    }
}
