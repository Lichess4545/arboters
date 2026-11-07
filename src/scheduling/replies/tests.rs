use super::*;

#[test]
fn every_line_of_a_quote_is_quoted() {
    assert_eq!(
        quoted("alice v bob\nwed 18:00"),
        "> alice v bob\n> wed 18:00"
    );
}
