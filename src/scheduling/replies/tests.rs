use time::macros::datetime;

use super::*;

#[test]
fn a_global_time_is_written_with_its_utc_offset() {
    assert_eq!(
        global_time(datetime!(2026-11-11 18:00 +02:00)),
        "<time:2026-11-11T16:00:00+00:00>"
    );
}

#[test]
fn every_line_of_a_quote_is_quoted() {
    assert_eq!(
        quoted("alice v bob\nwed 18:00"),
        "> alice v bob\n> wed 18:00"
    );
}
