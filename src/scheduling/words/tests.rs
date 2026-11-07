use super::*;

#[test]
fn punctuation_around_words_and_mention_markup_are_dropped() {
    for (text, words) in [
        (
            "@adrianchessnow:  v @mydogeatslemons: 4/15 2300 GMT",
            vec![
                "adrianchessnow",
                "v",
                "mydogeatslemons",
                "4/15",
                "2300",
                "GMT",
            ],
        ),
        (
            "<@U0DJTJ15W> (white pieces) vs <@U0YUPPF4H>, Saturday",
            vec![
                "U0DJTJ15W",
                "white",
                "pieces",
                "vs",
                "U0YUPPF4H",
                "Saturday",
            ],
        ),
        (
            "resonantpillow vs steiger07 : sunday 17.04. @ 16:00 GMT.",
            vec![
                "resonantpillow",
                "vs",
                "steiger07",
                "sunday",
                "17.04",
                "16:00",
                "GMT",
            ],
        ),
        (
            "@ctorh - @practicedave 18/4@18:00GMT",
            vec!["ctorh", "practicedave", "18/4", "18:00GMT"],
        ),
        (
            "@**Alice Smith|12** v @_**bob** wed 18:00",
            vec!["Alice", "Smith", "v", "bob", "wed", "18:00"],
        ),
        ("@**unclosed v bob", vec!["**unclosed", "v", "bob"]),
    ] {
        assert_eq!(words_of(text), words, "{text}");
    }
}
