use metrics::{Unit, counter, describe_counter};

use crate::game_monitor::League;

const REPORTS: &str = "arboters_game_reports_total";
const GAME_LINKS: &str = "arboters_game_links_total";

pub fn describe() {
    describe_counter!(
        REPORTS,
        Unit::Count,
        "Games judged for a league, by league and whether they were reported, invalid, declined, or failed to report"
    );
    describe_counter!(
        GAME_LINKS,
        Unit::Count,
        "Game links overheard in chat, by whether they were taken, posted where no league follows games, or unreadable on Lichess"
    );
}

pub(super) fn reported(league: &League) {
    report(league, "reported");
}

pub(super) fn invalid(league: &League) {
    report(league, "invalid");
}

pub(super) fn declined(league: &League) {
    report(league, "declined");
}

pub(super) fn report_failed(league: &League) {
    report(league, "failed");
}

fn report(league: &League, outcome: &'static str) {
    counter!(
        REPORTS,
        "league_source" => league.source.to_string(),
        "league_key" => league.key.to_string(),
        "outcome" => outcome,
    )
    .increment(1);
}

pub(super) fn game_link_taken() {
    game_link("taken");
}

pub(super) fn game_link_unfollowed() {
    game_link("unfollowed");
}

pub(super) fn game_link_unreadable() {
    game_link("unreadable");
}

fn game_link(outcome: &'static str) {
    counter!(GAME_LINKS, "outcome" => outcome).increment(1);
}
