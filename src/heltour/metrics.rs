use std::time::Duration;

use metrics::{
    Unit, counter, describe_counter, describe_gauge, describe_histogram, gauge, histogram,
};

use super::league::{MONITORED_SOURCE, Tag};

const PAIRING_UPDATE_RETRIES: &str = "arboters_heltour_pairing_update_retries_total";
const SYNC_DURATION: &str = "arboters_heltour_sync_duration_seconds";
const ACTIVE_LEAGUES: &str = "arboters_heltour_active_leagues";
const LEAGUE_SYNCS: &str = "arboters_heltour_league_syncs_total";

pub fn describe() {
    describe_counter!(
        PAIRING_UPDATE_RETRIES,
        Unit::Count,
        "Pairing updates sent to heltour again after a failure that may pass on its own"
    );
    describe_histogram!(
        SYNC_DURATION,
        Unit::Seconds,
        "How long a sync of heltour's leagues and fixtures took, by whether it read the leagues"
    );
    describe_gauge!(
        ACTIVE_LEAGUES,
        Unit::Count,
        "Leagues heltour last listed as active"
    );
    describe_counter!(
        LEAGUE_SYNCS,
        Unit::Count,
        "Reads of a league's current fixtures, by league and outcome"
    );
}

pub(super) fn pairing_update_retried() {
    counter!(PAIRING_UPDATE_RETRIES).increment(1);
}

pub(super) fn synced(took: Duration) {
    histogram!(SYNC_DURATION, "outcome" => "synced").record(took);
}

pub(super) fn sync_failed(took: Duration) {
    histogram!(SYNC_DURATION, "outcome" => "failed").record(took);
}

pub(super) fn leagues_active(leagues: usize) {
    gauge!(ACTIVE_LEAGUES).set(u32::try_from(leagues).unwrap_or(u32::MAX));
}

pub(super) fn fixtures_submitted(league: &Tag) {
    league_synced(league, "submitted");
}

pub(super) fn no_current_round(league: &Tag) {
    league_synced(league, "no_current_round");
}

pub(super) fn fixtures_unread(league: &Tag) {
    league_synced(league, "unread");
}

fn league_synced(league: &Tag, outcome: &'static str) {
    counter!(
        LEAGUE_SYNCS,
        "league_source" => MONITORED_SOURCE,
        "league_key" => league.to_string(),
        "outcome" => outcome,
    )
    .increment(1);
}
