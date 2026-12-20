use std::collections::{BTreeMap, BTreeSet};

use crate::game_monitor::League;
use crate::lichess;

use super::LeagueAccount;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sharing {
    #[default]
    Shared,
    Separate,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Unlinking {
    Allowed,
    #[default]
    Forbidden,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rules {
    pub accounts: Sharing,
    pub unlinking: Unlinking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Accounts(Sharing),
    Unlinking(Unlinking),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeagueRules(pub BTreeMap<League, Rules>);

impl LeagueRules {
    #[must_use]
    pub fn of(&self, league: &League) -> Rules {
        self.0.get(league).copied().unwrap_or_default()
    }

    #[must_use]
    pub fn shared_accounts(
        &self,
        linked: &BTreeMap<League, LeagueAccount>,
    ) -> BTreeSet<lichess::UserId> {
        linked
            .iter()
            .filter(|(league, _)| self.of(league).accounts == Sharing::Shared)
            .map(|(_, linked)| linked.account.clone())
            .collect()
    }
}
