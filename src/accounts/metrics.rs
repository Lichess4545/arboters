use metrics::{Unit, counter, describe_counter};

use super::{AccountsError, LeagueSiteStatus, LinkOutcome, UnlinkOutcome};

const LINKS: &str = "arboters_account_links_total";
const UNLINKS: &str = "arboters_account_unlinks_total";
const LEAGUE_SITE_CHECKS: &str = "arboters_league_site_checks_total";
const LEAGUE_SITE_REPAIRS: &str = "arboters_league_site_repairs_total";
const JOINS: &str = "arboters_joined_users_total";

pub fn describe() {
    describe_counter!(
        LINKS,
        Unit::Count,
        "Requests to link a Lichess account, by outcome"
    );
    describe_counter!(
        UNLINKS,
        Unit::Count,
        "Requests to unlink a Lichess account, by outcome"
    );
    describe_counter!(
        LEAGUE_SITE_CHECKS,
        Unit::Count,
        "Checks of whom the league site links a linked Lichess account to, by what it found"
    );
    describe_counter!(
        LEAGUE_SITE_REPAIRS,
        Unit::Count,
        "Separate leagues' Lichess accounts released on the league site, where arboters had linked them"
    );
    describe_counter!(
        JOINS,
        Unit::Count,
        "Chat users who joined, by whether a league player has their email"
    );
}

pub(super) fn link_asked(outcome: &Result<LinkOutcome, AccountsError>) {
    let outcome = match outcome {
        Ok(LinkOutcome::Linked(_)) => "linked",
        Ok(LinkOutcome::AlreadyLinked) => "already_linked",
        Ok(LinkOutcome::NotOffered) => "not_offered",
        Ok(LinkOutcome::OwnedByAnother) => "owned_by_another",
        Ok(LinkOutcome::OwnedByAnotherOnLeagueSite(_)) => "owned_by_another_on_league_site",
        Ok(LinkOutcome::OldSlackAccountOnLeagueSite(_)) => "old_slack_account_on_league_site",
        Ok(LinkOutcome::LeagueSiteUnavailable) => "league_site_unavailable",
        Err(_) => "failed",
    };
    counter!(LINKS, "outcome" => outcome).increment(1);
}

pub(super) fn unlink_asked(outcome: &Result<UnlinkOutcome, AccountsError>) {
    let outcome = match outcome {
        Ok(UnlinkOutcome::Unlinked { .. }) => "unlinked",
        Ok(UnlinkOutcome::Forbidden) => "forbidden",
        Ok(UnlinkOutcome::NotLinked) => "not_linked",
        Err(_) => "failed",
    };
    counter!(UNLINKS, "outcome" => outcome).increment(1);
}

pub(super) fn league_site_checked(status: LeagueSiteStatus) {
    let status = match status {
        LeagueSiteStatus::Linked => "linked",
        LeagueSiteStatus::HeldByAnother => "held_by_another",
        LeagueSiteStatus::OldSlackAccount => "old_slack_account",
        LeagueSiteStatus::Unchecked => "unchecked",
    };
    counter!(LEAGUE_SITE_CHECKS, "status" => status).increment(1);
}

pub(super) fn league_site_repaired() {
    counter!(LEAGUE_SITE_REPAIRS).increment(1);
}

pub(super) fn player_joined() {
    joined("player");
}

pub(super) fn unknown_user_joined() {
    joined("unknown");
}

pub(super) fn joined_user_unchecked() {
    joined("unchecked");
}

fn joined(identity: &'static str) {
    counter!(JOINS, "identity" => identity).increment(1);
}
