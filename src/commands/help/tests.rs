use super::*;

const PAGES: [(&str, &str); 2] = [("schedule", "schedule"), ("reschedule", "schedule")];

#[test]
fn help_alone_asks_for_the_contents() {
    for text in ["help", "Help", " help "] {
        assert_eq!(asked_for_help(text, PAGES), Some(Help::Contents), "{text}");
    }
}

#[test]
fn help_with_a_command_asks_for_its_page_even_with_a_small_typo() {
    for text in [
        "help schedule",
        "help Reschedule",
        "help shedule",
        "help schedule me",
    ] {
        assert_eq!(
            asked_for_help(text, PAGES),
            Some(Help::Page("schedule")),
            "{text}"
        );
    }
}

#[test]
fn help_with_an_unknown_command_asks_for_the_contents() {
    assert_eq!(asked_for_help("help tell", PAGES), Some(Help::Contents));
}

#[test]
fn other_messages_are_not_asking_for_help() {
    for text in ["", "schedule", "helper", "tell me help"] {
        assert_eq!(asked_for_help(text, PAGES), None, "{text}");
    }
}
