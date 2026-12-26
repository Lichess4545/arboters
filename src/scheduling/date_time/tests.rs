use time::macros::datetime;

use super::*;
use crate::scheduling::words::words_of;

const MID_APRIL: Window = Window {
    starts: datetime!(2016-04-11 22:00 UTC),
    ends: datetime!(2016-04-18 22:00 UTC),
};
const APRIL_15: OffsetDateTime = datetime!(2016-04-15 00:00 UTC);
const END_OF_APRIL: Window = Window {
    starts: datetime!(2016-04-25 22:00 UTC),
    ends: datetime!(2016-05-02 22:00 UTC),
};
const APRIL_28: OffsetDateTime = datetime!(2016-04-28 00:00 UTC);
const END_OF_JULY: Window = Window {
    starts: datetime!(2016-07-25 22:00 UTC),
    ends: datetime!(2016-08-01 22:00 UTC),
};
const JULY_27: OffsetDateTime = datetime!(2016-07-27 00:00 UTC);
const MID_JULY: Window = Window {
    starts: datetime!(2016-07-11 22:00 UTC),
    ends: datetime!(2016-07-18 22:00 UTC),
};
const JULY_17: OffsetDateTime = datetime!(2016-07-17 00:00 UTC);
const NOVEMBER: Window = Window {
    starts: datetime!(2026-11-09 11:00 UTC),
    ends: datetime!(2026-11-16 11:00 UTC),
};
const NOVEMBER_10: OffsetDateTime = datetime!(2026-11-10 08:00 UTC);

fn reading(
    message: &str,
    players: [&str; 2],
    window: Window,
    now: OffsetDateTime,
) -> Option<Reading> {
    let words = words_of(message);
    let date: Vec<&str> = words
        .iter()
        .map(String::as_str)
        .filter(|word| {
            !players
                .iter()
                .any(|player| word.eq_ignore_ascii_case(player))
        })
        .collect();
    read(&date, window, now)
}

fn within(window: Window, now: OffsetDateTime, messages: &[(&str, [&str; 2], OffsetDateTime)]) {
    for (message, players, expected) in messages {
        assert_eq!(
            reading(message, *players, window, now),
            Some(Reading::Within(*expected)),
            "{message}"
        );
    }
}

const MID_APRIL_MESSAGES: [(&str, [&str; 2], OffsetDateTime); 36] = [
    (
        "@autotelic v @explodingllama 4/16 @ 0900 GMT",
        ["autotelic", "explodingllama"],
        datetime!(2016-04-16 09:00 UTC),
    ),
    (
        "@adrianchessnow:  v @mydogeatslemons: 4/15 2300 GMT",
        ["adrianchessnow", "mydogeatslemons"],
        datetime!(2016-04-15 23:00 UTC),
    ),
    (
        "@juansnow v @jimcube27 4/17 @ 1030 GMT",
        ["juansnow", "jimcube27"],
        datetime!(2016-04-17 10:30 UTC),
    ),
    (
        "@mrrobot v @ashkanjah 4/16 @ 1400 GMT",
        ["mrrobot", "ashkanjah"],
        datetime!(2016-04-16 14:00 UTC),
    ),
    (
        "@rreyv vs @krzem 4/17 (sunday) 15:00 GMT",
        ["rreyv", "krzem"],
        datetime!(2016-04-17 15:00 UTC),
    ),
    (
        "@atrophied vs @jaivl 4/14 20:00",
        ["atrophied", "jaivl"],
        datetime!(2016-04-14 20:00 UTC),
    ),
    (
        "reschedule @modakshantanu vs @hakonj April 14th 7:00 GMT",
        ["modakshantanu", "hakonj"],
        datetime!(2016-04-14 07:00 UTC),
    ),
    (
        "@quirked vs @vishysoisse 4/14 21:00 GMT",
        ["quirked", "vishysoisse"],
        datetime!(2016-04-14 21:00 UTC),
    ),
    (
        "@theino: vs @cactus 4/14 2:30 gmt",
        ["theino", "cactus"],
        datetime!(2016-04-14 02:30 UTC),
    ),
    (
        "@seb32 vs @ Petruchio 4/15 23:00 GMT.",
        ["seb32", "petruchio"],
        datetime!(2016-04-15 23:00 UTC),
    ),
    (
        "@soldadofiel vs @durchnachtundwind Wednesday 4/13 23.09 GMT",
        ["soldadofiel", "durchnachtundwind"],
        datetime!(2016-04-13 23:09 UTC),
    ),
    (
        "@greyhawk vs @immortality  thursday 4/14  2100 GMT",
        ["greyhawk", "immortality"],
        datetime!(2016-04-14 21:00 UTC),
    ),
    (
        "@nacional100 vs @tnan123 Friday 4/15 @ 14:00 GMT",
        ["nacional100", "tnan123"],
        datetime!(2016-04-15 14:00 UTC),
    ),
    (
        "hillrp vs @endrawes0  0100 GMT 17/4/16",
        ["hillrp", "endrawes0"],
        datetime!(2016-04-17 01:00 UTC),
    ),
    (
        "@saschlars vs @preserve April 16th at 12:00 GMT",
        ["saschlars", "preserve"],
        datetime!(2016-04-16 12:00 UTC),
    ),
    (
        "reschedule: @modakshantanu  vs @hakonj April 14th @ 15:00 GMT",
        ["modakshantanu", "hakonj"],
        datetime!(2016-04-14 15:00 UTC),
    ),
    (
        "@ihaterbf vs @hyzer 4/16 22:00 GMT",
        ["ihaterbf", "hyzer"],
        datetime!(2016-04-16 22:00 UTC),
    ),
    (
        "@djcrisce vs @zantawb 4/15 00:00 GMT",
        ["djcrisce", "zantawb"],
        datetime!(2016-04-15 00:00 UTC),
    ),
    (
        "@jptriton vs @cyanfish Thurs April 14 @ 18:00 GMT",
        ["jptriton", "cyanfish"],
        datetime!(2016-04-14 18:00 UTC),
    ),
    (
        "@narud vs @lakinwecker 4/16 17:00 GMT",
        ["narud", "lakinwecker"],
        datetime!(2016-04-16 17:00 UTC),
    ),
    (
        "@jyr vs @droodjerky  15/04 at 17:00 GMT",
        ["jyr", "droodjerky"],
        datetime!(2016-04-15 17:00 UTC),
    ),
    (
        "@chill5555 vs @doganof 15/04 at 17:00 GMT",
        ["chill5555", "doganof"],
        datetime!(2016-04-15 17:00 UTC),
    ),
    (
        "@oldtom v @bramminator  04/17 @ 16:15 GMT",
        ["oldtom", "bramminator"],
        datetime!(2016-04-17 16:15 UTC),
    ),
    (
        "@ctorh - @practicedave 18/4@18:00GMT",
        ["ctorh", "practicedave"],
        datetime!(2016-04-18 18:00 UTC),
    ),
    (
        "@boviced v @hoxhound April 14, 16:00 GMT",
        ["boviced", "hoxhound"],
        datetime!(2016-04-14 16:00 UTC),
    ),
    (
        "@pasternak v @riemannn, April 14, 20:00 GMT",
        ["pasternak", "riemannn"],
        datetime!(2016-04-14 20:00 UTC),
    ),
    (
        "@angborxley v @theknug April 17th 13:30 GMT",
        ["angborxley", "theknug"],
        datetime!(2016-04-17 13:30 UTC),
    ),
    (
        "@modakshantanu v @hakonj April 13th 07:00 GMT",
        ["modakshantanu", "hakonj"],
        datetime!(2016-04-13 07:00 UTC),
    ),
    (
        "<@U0DJTJ15W>: vs <@U0YUPPF4H> 04/16/16 00:00 GMT",
        ["u0djtj15w", "u0yuppf4h"],
        datetime!(2016-04-16 00:00 UTC),
    ),
    (
        "<@U0DJTJ15W> (white pieces) vs <@U0YUPPF4H> (Black pieces) Saturday, 4/17 @20:00 GMT",
        ["u0djtj15w", "u0yuppf4h"],
        datetime!(2016-04-17 20:00 UTC),
    ),
    (
        "imakethenews vs. riemannn  4/17 00:00 GMT",
        ["imakethenews", "riemannn"],
        datetime!(2016-04-17 00:00 UTC),
    ),
    (
        "resonantpillow vs steiger07 : sunday 17.04. @ 16:00 GMT",
        ["resonantpillow", "steiger07"],
        datetime!(2016-04-17 16:00 UTC),
    ),
    (
        "supervj: v ecstaticbroccoli Wednesday 19:00 GMT",
        ["supervj", "ecstaticbroccoli"],
        datetime!(2016-04-13 19:00 UTC),
    ),
    (
        "supervj: v ecstaticbroccoli Wednesday 19:00 UTC",
        ["supervj", "ecstaticbroccoli"],
        datetime!(2016-04-13 19:00 UTC),
    ),
    (
        "@ronaldulyssesswanson \u{2013} @esolcneveton on Saturday, April 16th at 14:00 GMT.",
        ["ronaldulyssesswanson", "esolcneveton"],
        datetime!(2016-04-16 14:00 UTC),
    ),
    (
        "@ronaldulyssesswanson \u{2013} @esolcneveton rescheduled to Sunday, April 17th at 14:00 GMT.",
        ["ronaldulyssesswanson", "esolcneveton"],
        datetime!(2016-04-17 14:00 UTC),
    ),
];

#[test]
fn chessters_messages_from_the_middle_of_april_are_read() {
    within(MID_APRIL, APRIL_15, &MID_APRIL_MESSAGES);
}

#[test]
fn chessters_messages_from_the_end_of_april_are_read() {
    within(
        END_OF_APRIL,
        APRIL_28,
        &[
            (
                "steiger07 vs matuiss2 Sun 01.05.2016 @ 16:00 GMT",
                ["steiger07", "matuiss2"],
                datetime!(2016-05-01 16:00 UTC),
            ),
            (
                "steiger07 vs matuiss2 01.05.2016 @ 16:00 GMT",
                ["steiger07", "matuiss2"],
                datetime!(2016-05-01 16:00 UTC),
            ),
            (
                "@steiger07 vs @matuiss2 5/1 @ 16:00 GMT",
                ["steiger07", "matuiss2"],
                datetime!(2016-05-01 16:00 UTC),
            ),
            (
                "@theknug: vs. @fradtheimpaler Sat. 4/30 at 14:00 GMT",
                ["theknug", "fradtheimpaler"],
                datetime!(2016-04-30 14:00 UTC),
            ),
            (
                "@theknug - @fradtheimpaler saturday 30/4 14 GMT",
                ["theknug", "fradtheimpaler"],
                datetime!(2016-04-30 14:00 UTC),
            ),
            (
                "captncarter vs Kimaga 17.00 GMT 27-04",
                ["captncarter", "kimaga"],
                datetime!(2016-04-27 17:00 UTC),
            ),
        ],
    );
}

#[test]
fn chessters_messages_from_july_are_read() {
    within(
        END_OF_JULY,
        JULY_27,
        &[
            (
                "joecupojoe vs carbon752 7/30 @ 13:30 GMT",
                ["joecupojoe", "carbon752"],
                datetime!(2016-07-30 13:30 UTC),
            ),
            (
                "joecupojoe carbon752 7/30 @ 13:30 GMT",
                ["joecupojoe", "carbon752"],
                datetime!(2016-07-30 13:30 UTC),
            ),
            (
                "joecupojoe vs carbon752 7/30 13:30",
                ["joecupojoe", "carbon752"],
                datetime!(2016-07-30 13:30 UTC),
            ),
            (
                "joecupojoe vs carbon752 7/28 23:30",
                ["joecupojoe", "carbon752"],
                datetime!(2016-07-28 23:30 UTC),
            ),
            (
                "heidman vs icendoan 7/30 @ 10:30",
                ["heidman", "icendoan"],
                datetime!(2016-07-30 10:30 UTC),
            ),
        ],
    );
    within(
        MID_JULY,
        JULY_17,
        &[
            (
                "p_implies_q vs hairbert 7/17 13:30",
                ["p_implies_q", "hairbert"],
                datetime!(2016-07-17 13:30 UTC),
            ),
            (
                "p_implies_q vs hairbert 07/17 @13:30",
                ["p_implies_q", "hairbert"],
                datetime!(2016-07-17 13:30 UTC),
            ),
        ],
    );
}

#[test]
fn chessters_times_up_to_the_end_of_the_round_are_within_it() {
    for time in ["2200", "2159", "2130", "2101", "2100", "2059", "2030"] {
        let message = format!("@autotelic v @explodingllama 4/18 @ {time} GMT");
        assert!(
            matches!(
                reading(
                    &message,
                    ["autotelic", "explodingllama"],
                    MID_APRIL,
                    APRIL_15
                ),
                Some(Reading::Within(_))
            ),
            "{message}"
        );
    }
}

#[test]
fn chessters_times_after_the_end_of_the_round_are_outside_it() {
    for (message, expected) in [
        (
            "@autotelic v @explodingllama 4/19 @ 0900 GMT",
            datetime!(2016-04-19 09:00 UTC),
        ),
        (
            "@autotelic v @explodingllama 4/18 @ 2230 GMT",
            datetime!(2016-04-18 22:30 UTC),
        ),
        (
            "@autotelic v @explodingllama 4/18 @ 2201 GMT",
            datetime!(2016-04-18 22:01 UTC),
        ),
        (
            "narud vs lakinwecker 04/18 @ 23:56 GMT",
            datetime!(2016-04-18 23:56 UTC),
        ),
    ] {
        assert_eq!(
            reading(
                message,
                ["autotelic", "explodingllama"],
                MID_APRIL,
                APRIL_15
            )
            .or_else(|| reading(
                message,
                ["narud", "lakinwecker"],
                MID_APRIL,
                APRIL_15
            )),
            Some(Reading::Outside(expected)),
            "{message}"
        );
    }
}

#[test]
fn twelve_hour_times_short_weekdays_and_ordinals_are_read() {
    within(
        NOVEMBER,
        NOVEMBER_10,
        &[
            (
                "alice v bob thurs 9pm gmt",
                ["alice", "bob"],
                datetime!(2026-11-12 21:00 UTC),
            ),
            (
                "alice v bob Friday 13th 14:30 UTC",
                ["alice", "bob"],
                datetime!(2026-11-13 14:30 UTC),
            ),
            (
                "alice v bob nov 13 14:30",
                ["alice", "bob"],
                datetime!(2026-11-13 14:30 UTC),
            ),
            (
                "alice v bob friday 9:30pm",
                ["alice", "bob"],
                datetime!(2026-11-13 21:30 UTC),
            ),
            (
                "alice v bob 12am saturday",
                ["alice", "bob"],
                datetime!(2026-11-14 00:00 UTC),
            ),
            (
                "alice v bob sunday 12 pm",
                ["alice", "bob"],
                datetime!(2026-11-15 12:00 UTC),
            ),
            (
                "alice v bob 2026-11-11 18:00",
                ["alice", "bob"],
                datetime!(2026-11-11 18:00 UTC),
            ),
        ],
    );
}

#[test]
fn a_weekday_that_starts_and_ends_the_round_is_the_day_the_time_is_within() {
    within(
        NOVEMBER,
        NOVEMBER_10,
        &[
            (
                "alice v bob monday 18:00",
                ["alice", "bob"],
                datetime!(2026-11-09 18:00 UTC),
            ),
            (
                "alice v bob monday 09:00",
                ["alice", "bob"],
                datetime!(2026-11-16 09:00 UTC),
            ),
        ],
    );
}

#[test]
fn a_weekday_twice_within_a_long_round_is_the_one_to_come() {
    let two_weeks = Window {
        starts: datetime!(2026-11-02 11:00 UTC),
        ends: datetime!(2026-11-16 11:00 UTC),
    };

    assert_eq!(
        reading(
            "alice v bob wed 18:00",
            ["alice", "bob"],
            two_weeks,
            NOVEMBER_10
        ),
        Some(Reading::Within(datetime!(2026-11-11 18:00 UTC)))
    );
}

#[test]
fn a_round_across_new_year_reads_dates_in_either_year() {
    let new_year = Window {
        starts: datetime!(2026-12-28 11:00 UTC),
        ends: datetime!(2027-01-04 11:00 UTC),
    };

    assert_eq!(
        reading(
            "alice v bob 1/2 18:00",
            ["alice", "bob"],
            new_year,
            datetime!(2026-12-30 08:00 UTC)
        ),
        Some(Reading::Within(datetime!(2027-01-02 18:00 UTC)))
    );
}

#[test]
fn a_named_month_and_day_outside_the_round_is_read_as_outside_it() {
    assert_eq!(
        reading(
            "alice v bob november 20th 18:00",
            ["alice", "bob"],
            NOVEMBER,
            NOVEMBER_10
        ),
        Some(Reading::Outside(datetime!(2026-11-20 18:00 UTC)))
    );
}

#[test]
fn a_zulip_global_time_is_read_at_its_offset() {
    let wednesday = datetime!(2026-11-11 18:00 UTC);
    within(
        NOVEMBER,
        NOVEMBER_10,
        &[
            (
                "alice v bob <time:2026-11-11T19:00:00+01:00>",
                ["alice", "bob"],
                wednesday,
            ),
            (
                "alice v bob <time:2026-11-11T18:00:00Z>",
                ["alice", "bob"],
                wednesday,
            ),
            (
                "<time:2026-11-11T13:00:00-05:00>",
                ["alice", "bob"],
                wednesday,
            ),
        ],
    );
}

#[test]
fn a_zulip_global_time_outside_the_round_is_read_as_outside_it() {
    assert_eq!(
        reading(
            "alice v bob <time:2026-11-20T10:00:00+01:00>",
            ["alice", "bob"],
            NOVEMBER,
            NOVEMBER_10
        ),
        Some(Reading::Outside(datetime!(2026-11-20 09:00 UTC)))
    );
}

#[test]
fn schedule_scheduled_and_reschedule_wording_only_sets_the_time() {
    let wednesday = datetime!(2026-11-11 18:00 UTC);
    within(
        NOVEMBER,
        NOVEMBER_10,
        &[
            (
                "alice v bob scheduled for wed 18:00",
                ["alice", "bob"],
                wednesday,
            ),
            (
                "alice v bob schedule: wed 18:00",
                ["alice", "bob"],
                wednesday,
            ),
            (
                "alice v bob rescheduled to wed 18:00",
                ["alice", "bob"],
                wednesday,
            ),
            ("reschedule wed 18:00", ["alice", "bob"], wednesday),
            ("wed 18:00", ["alice", "bob"], wednesday),
        ],
    );
}

#[test]
fn messages_without_a_date_and_a_time_or_with_other_words_are_not_read() {
    for message in [
        "alice v bob",
        "alice v bob 18:00",
        "alice v bob wednesday",
        "alice v bob good game, 1-0",
        "alice v bob I can't do wed 18:00",
        "alice v bob wed 25:00",
        "alice v bob wed 9",
        "alice v bob wed 13pm",
        "alice v bob wed thu 18:00",
        "alice v bob 18:00 UTC+2 wed",
        "alice v bob I can't do <time:2026-11-11T18:00:00Z>",
        "alice v bob <time:2026-11-11T18:00:00Z> <time:2026-11-12T18:00:00Z>",
        "alice v bob <time:tomorrow>",
    ] {
        assert_eq!(
            reading(message, ["alice", "bob"], NOVEMBER, NOVEMBER_10),
            None,
            "{message}"
        );
    }
}
