use super::*;
use crate::commands::Help;

fn registering(scope: Scope, intent: Intent, league: &str) -> Action {
    Action::Register {
        scope,
        intent,
        league: WrittenLeague::try_new(league).unwrap(),
    }
}

#[test]
fn register_names_the_scope_the_intent_and_the_league() {
    for (text, expected) in [
        (
            "register this channel for scheduling in lonewolf",
            registering(Scope::Channel, Intent::Scheduling, "lonewolf"),
        ),
        (
            "Register topic for games in Lone Wolf",
            registering(Scope::Topic, Intent::Games, "lone wolf"),
        ),
        (
            "register this topic for scheduling in 45+45",
            registering(Scope::Topic, Intent::Scheduling, "45+45"),
        ),
    ] {
        assert_eq!(parse(text), Some(expected), "{text}");
    }
}

#[test]
fn a_register_command_missing_a_part_is_a_mistake() {
    for text in [
        "register",
        "register this channel",
        "register this channel for scheduling",
        "register this channel for scheduling in",
        "register this server for scheduling in lonewolf",
        "register this channel for chatting in lonewolf",
        "register this channel scheduling lonewolf",
    ] {
        assert_eq!(
            parse(text),
            Some(Action::Mistake(Mistake::Register)),
            "{text}"
        );
    }
}

#[test]
fn registrations_are_listed_and_removed_by_id() {
    for (text, expected) in [
        ("registration list", Action::List),
        ("registrations", Action::List),
        ("registration remove 4", Action::Remove(RegistrationId(4))),
        ("registration remove #4", Action::Remove(RegistrationId(4))),
        ("registration remove four", Action::Mistake(Mistake::Id)),
        (
            "registration rename 4",
            Action::Mistake(Mistake::Registration),
        ),
    ] {
        assert_eq!(parse(text), Some(expected), "{text}");
    }
}

#[test]
fn other_messages_are_left_to_other_commands() {
    for text in ["", "tell me when a game starts in lonewolf", "registered"] {
        assert_eq!(parse(text), None, "{text}");
    }
    assert_eq!(parse("help"), Some(Action::Help(Help::Contents)));
}
