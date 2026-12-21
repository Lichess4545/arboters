use metrics::{Unit, counter, describe_counter, describe_gauge, gauge};

use crate::lichess::FeedError;

use super::League;
use super::event::{GameChange, GameEvent};

const GAME_EVENTS: &str = "arboters_game_events_total";
const LEAGUE_GAME_EVENTS: &str = "arboters_league_game_events_total";
const FIXTURE_GAMES: &str = "arboters_fixture_games";
const WATCHED_USERS: &str = "arboters_watched_lichess_users";
const FEED_CONNECTIONS: &str = "arboters_game_feed_connections";
const FEED_CONNECTS: &str = "arboters_game_feed_connects_total";
const FEED_STOPS: &str = "arboters_game_feed_stops_total";
const FEED_LINES: &str = "arboters_game_feed_lines_total";
const RECHECKS: &str = "arboters_game_rechecks_total";

pub fn describe() {
    describe_counter!(
        GAME_EVENTS,
        Unit::Count,
        "Game changes seen, by change and whether they were published, already published, or could not be recorded"
    );
    describe_counter!(
        LEAGUE_GAME_EVENTS,
        Unit::Count,
        "Published game changes, by each league whose fixtures the game is in"
    );
    describe_gauge!(
        FIXTURE_GAMES,
        Unit::Count,
        "Games in each league's active fixtures"
    );
    describe_gauge!(
        WATCHED_USERS,
        Unit::Count,
        "Lichess users the game monitor watches"
    );
    describe_gauge!(
        FEED_CONNECTIONS,
        Unit::Count,
        "Lichess game feeds the game monitor keeps open"
    );
    describe_counter!(
        FEED_CONNECTS,
        Unit::Count,
        "Times a Lichess game feed connected"
    );
    describe_counter!(
        FEED_STOPS,
        Unit::Count,
        "Times a Lichess game feed ended or failed, by reason"
    );
    describe_counter!(
        FEED_LINES,
        Unit::Count,
        "Lines read from the Lichess game feeds, by whether they held a game or a heartbeat"
    );
    describe_counter!(
        RECHECKS,
        Unit::Count,
        "Requests for a fixture's finished games, by outcome"
    );
}

pub(super) fn game_event_published(event: &GameEvent) {
    game_event(&event.change, "published");
    for league in event.leagues() {
        counter!(
            LEAGUE_GAME_EVENTS,
            "league_source" => league.source.to_string(),
            "league_key" => league.key.to_string(),
            "change" => change_label(&event.change),
        )
        .increment(1);
    }
}

pub(super) fn game_event_repeated(change: &GameChange) {
    game_event(change, "repeated");
}

pub(super) fn game_event_unrecorded(change: &GameChange) {
    game_event(change, "unrecorded");
}

fn game_event(change: &GameChange, outcome: &'static str) {
    counter!(GAME_EVENTS, "change" => change_label(change), "outcome" => outcome).increment(1);
}

const fn change_label(change: &GameChange) -> &'static str {
    match change {
        GameChange::Started(_) => "started",
        GameChange::Decided { .. } => "decided",
        GameChange::Void { .. } => "void",
    }
}

pub(super) fn fixtures_active(league: &League, games: usize) {
    fixture_games(league).set(count(games));
}

pub(super) fn fixtures_complete(league: &League) {
    fixture_games(league).set(0);
}

fn fixture_games(league: &League) -> metrics::Gauge {
    gauge!(
        FIXTURE_GAMES,
        "league_source" => league.source.to_string(),
        "league_key" => league.key.to_string(),
    )
}

pub(super) fn watching(users: usize, connections: usize) {
    gauge!(WATCHED_USERS).set(count(users));
    gauge!(FEED_CONNECTIONS).set(count(connections));
}

pub(super) fn feed_connected() {
    counter!(FEED_CONNECTS).increment(1);
}

pub(super) fn feed_stopped(failure: Option<&FeedError>) {
    counter!(FEED_STOPS, "reason" => stop_reason(failure)).increment(1);
}

const fn stop_reason(failure: Option<&FeedError>) -> &'static str {
    match failure {
        None => "ended",
        Some(FeedError::RateLimited) => "rate_limited",
        Some(FeedError::Inactive(_)) => "inactive",
        Some(FeedError::Unavailable(_)) => "unavailable",
        Some(FeedError::Undecodable { .. }) => "undecodable",
        Some(FeedError::LineTooLong { .. }) => "line_too_long",
    }
}

pub(super) fn feed_heartbeat_read() {
    counter!(FEED_LINES, "line" => "heartbeat").increment(1);
}

pub(super) fn feed_game_read() {
    counter!(FEED_LINES, "line" => "game").increment(1);
}

pub(super) fn rechecked() {
    recheck("checked");
}

pub(super) fn recheck_rate_limited() {
    recheck("rate_limited");
}

pub(super) fn recheck_failed() {
    recheck("failed");
}

fn recheck(outcome: &'static str) {
    counter!(RECHECKS, "outcome" => outcome).increment(1);
}

fn count(items: usize) -> u32 {
    u32::try_from(items).unwrap_or(u32::MAX)
}
