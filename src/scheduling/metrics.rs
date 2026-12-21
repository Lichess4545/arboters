use metrics::{Unit, counter, describe_counter};

use crate::game_monitor::League;

use super::date_time::Reading;
use super::replies::Asked;

const TIME_READINGS: &str = "arboters_schedule_time_readings_total";
const SCHEDULES: &str = "arboters_game_schedules_total";

pub fn describe() {
    describe_counter!(
        TIME_READINGS,
        Unit::Count,
        "Times read for a found pairing, by whether the bot was asked or overheard and whether the time was unreadable, outside its round, or within it"
    );
    describe_counter!(
        SCHEDULES,
        Unit::Count,
        "Games sent to their league to schedule, by league and whether the league scheduled, refused, or could not be asked"
    );
}

pub(super) fn time_read(asked: Asked, reading: Option<&Reading>) {
    let reading = match reading {
        None => "unreadable",
        Some(Reading::Outside(_)) => "outside_round",
        Some(Reading::Within(_)) => "within_round",
    };
    counter!(TIME_READINGS, "asked" => asked_label(asked), "reading" => reading).increment(1);
}

const fn asked_label(asked: Asked) -> &'static str {
    match asked {
        Asked::Directly => "directly",
        Asked::Overheard => "overheard",
    }
}

pub(super) fn scheduled(league: &League) {
    schedule(league, "scheduled");
}

pub(super) fn schedule_refused(league: &League) {
    schedule(league, "refused");
}

pub(super) fn schedule_failed(league: &League) {
    schedule(league, "failed");
}

fn schedule(league: &League, outcome: &'static str) {
    counter!(
        SCHEDULES,
        "league_source" => league.source.to_string(),
        "league_key" => league.key.to_string(),
        "outcome" => outcome,
    )
    .increment(1);
}
