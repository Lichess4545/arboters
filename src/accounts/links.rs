use std::collections::{BTreeMap, BTreeSet};

use crate::chat::ChatUserId;
use crate::game_monitor::League;
use crate::lichess;

use super::{LeagueAccount, LeagueName, LeagueRules, NamedLeague, Sharing, Unlinking};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    Shared,
    Separate(League),
}

impl Slot {
    #[must_use]
    pub const fn league(&self) -> Option<&League> {
        match self {
            Self::Separate(league) => Some(league),
            Self::Shared => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    SignedInAs(lichess::UserId),
    Use(lichess::UserId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Holding {
    Linked {
        account: lichess::UserId,
        unlinking: Unlinking,
    },
    Empty {
        usable: BTreeSet<lichess::UserId>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Shared {
        leagues: Vec<LeagueName>,
        holding: Holding,
    },
    Separate {
        league: NamedLeague,
        holding: Holding,
    },
}

impl Row {
    #[must_use]
    pub fn slot(&self) -> Slot {
        match self {
            Self::Shared { .. } => Slot::Shared,
            Self::Separate { league, .. } => Slot::Separate(league.league.clone()),
        }
    }

    #[must_use]
    pub const fn holding(&self) -> &Holding {
        match self {
            Self::Shared { holding, .. } | Self::Separate { holding, .. } => holding,
        }
    }

    fn new_link(&self, account: &lichess::UserId) -> NewLink {
        match self {
            Self::Shared { .. } => NewLink::Shared(account.clone()),
            Self::Separate { league, .. } => NewLink::Separate(league.clone(), account.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewLink {
    Shared(lichess::UserId),
    Separate(NamedLeague, lichess::UserId),
}

impl NewLink {
    #[must_use]
    pub const fn account(&self) -> &lichess::UserId {
        match self {
            Self::Shared(account) | Self::Separate(_, account) => account,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedAccount {
    pub account: lichess::UserId,
    pub owner: ChatUserId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkOutcome {
    Linked(NewLink),
    AlreadyLinked,
    NotOffered,
    OwnedByAnother,
    OwnedByAnotherOnLeagueSite(lichess::UserId),
    OldSlackAccountOnLeagueSite(lichess::UserId),
    LeagueSiteUnavailable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnlinkOutcome {
    Unlinked { freed: Option<lichess::UserId> },
    Forbidden,
    NotLinked,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Links {
    pub shared: Option<lichess::UserId>,
    pub separate: BTreeMap<League, LeagueAccount>,
}

impl Links {
    #[must_use]
    pub fn rows(&self, rules: &LeagueRules, open: &[NamedLeague]) -> Vec<Row> {
        let mut rows = vec![self.shared_row(rules, open)];
        rows.extend(
            self.separate_leagues(rules, open)
                .into_iter()
                .map(|league| self.separate_row(league, rules)),
        );
        rows
    }

    #[must_use]
    pub fn link(
        &self,
        slot: &Slot,
        choice: &Choice,
        rules: &LeagueRules,
        open: &[NamedLeague],
    ) -> LinkOutcome {
        let Some(row) = self.row(slot, rules, open) else {
            return LinkOutcome::NotOffered;
        };
        match (row.holding(), choice) {
            (Holding::Linked { .. }, _) => LinkOutcome::AlreadyLinked,
            (Holding::Empty { usable }, Choice::Use(account)) if !usable.contains(account) => {
                LinkOutcome::NotOffered
            }
            (Holding::Empty { .. }, Choice::Use(account) | Choice::SignedInAs(account)) => {
                LinkOutcome::Linked(row.new_link(account))
            }
        }
    }

    #[must_use]
    pub fn plays(&self, league: &League, rules: &LeagueRules) -> Option<&lichess::UserId> {
        match rules.of(league).accounts {
            Sharing::Shared => self.shared.as_ref(),
            Sharing::Separate => self.separate.get(league).map(|linked| &linked.account),
        }
    }

    #[must_use]
    pub fn unlink(&self, slot: &Slot, rules: &LeagueRules, open: &[NamedLeague]) -> UnlinkOutcome {
        match self.row(slot, rules, open).as_ref().map(Row::holding) {
            Some(Holding::Linked {
                account,
                unlinking: Unlinking::Allowed,
            }) => UnlinkOutcome::Unlinked {
                freed: self.freed_by_unlinking(account),
            },
            Some(Holding::Linked {
                unlinking: Unlinking::Forbidden,
                ..
            }) => UnlinkOutcome::Forbidden,
            Some(Holding::Empty { .. }) | None => UnlinkOutcome::NotLinked,
        }
    }

    fn row(&self, slot: &Slot, rules: &LeagueRules, open: &[NamedLeague]) -> Option<Row> {
        self.rows(rules, open)
            .into_iter()
            .find(|row| &row.slot() == slot)
    }

    fn shared_row(&self, rules: &LeagueRules, open: &[NamedLeague]) -> Row {
        let shared: Vec<&NamedLeague> = open
            .iter()
            .filter(|open| rules.of(&open.league).accounts == Sharing::Shared)
            .collect();
        let unlinking = if shared
            .iter()
            .all(|league| rules.of(&league.league).unlinking == Unlinking::Allowed)
        {
            Unlinking::Allowed
        } else {
            Unlinking::Forbidden
        };
        Row::Shared {
            leagues: shared
                .into_iter()
                .map(|league| league.name.clone())
                .collect(),
            holding: self.holding(self.shared.as_ref(), unlinking),
        }
    }

    fn separate_leagues(&self, rules: &LeagueRules, open: &[NamedLeague]) -> Vec<NamedLeague> {
        let linked_elsewhere = self
            .separate
            .iter()
            .filter(|(league, _)| !open.iter().any(|open| &open.league == *league))
            .map(|(league, linked)| NamedLeague {
                league: league.clone(),
                name: linked.name.clone(),
            });
        open.iter()
            .cloned()
            .chain(linked_elsewhere)
            .filter(|league| rules.of(&league.league).accounts == Sharing::Separate)
            .collect()
    }

    fn separate_row(&self, league: NamedLeague, rules: &LeagueRules) -> Row {
        let linked = self
            .separate
            .get(&league.league)
            .map(|linked| &linked.account);
        Row::Separate {
            holding: self.holding(linked, rules.of(&league.league).unlinking),
            league,
        }
    }

    fn holding(&self, linked: Option<&lichess::UserId>, unlinking: Unlinking) -> Holding {
        linked.map_or_else(
            || Holding::Empty {
                usable: self.accounts(),
            },
            |account| Holding::Linked {
                account: account.clone(),
                unlinking,
            },
        )
    }

    fn linked(&self) -> impl Iterator<Item = &lichess::UserId> {
        self.shared
            .iter()
            .chain(self.separate.values().map(|linked| &linked.account))
    }

    #[must_use]
    pub fn accounts(&self) -> BTreeSet<lichess::UserId> {
        self.linked().cloned().collect()
    }

    fn freed_by_unlinking(&self, account: &lichess::UserId) -> Option<lichess::UserId> {
        let links = self.linked().filter(|linked| *linked == account).count();
        (links == 1).then(|| account.clone())
    }
}
