use super::*;
use crate::commands::Help;

fn setting(league: &str, rule: Rule) -> Action {
    Action::Set {
        league: WrittenLeague::try_new(league).unwrap(),
        rule,
    }
}

#[test]
fn a_rule_names_the_league_the_setting_and_its_value() {
    for (text, expected) in [
        (
            "league blindfold accounts separate",
            setting("blindfold", Rule::Accounts(Sharing::Separate)),
        ),
        (
            "League Lone Wolf accounts are shared",
            setting("lone wolf", Rule::Accounts(Sharing::Shared)),
        ),
        (
            "league 45+45 unlinking forbidden",
            setting("45+45", Rule::Unlinking(Unlinking::Forbidden)),
        ),
        (
            "league team4545 unlinking is allowed",
            setting("team4545", Rule::Unlinking(Unlinking::Allowed)),
        ),
    ] {
        assert_eq!(parse(text), Some(expected), "{text}");
    }
}

#[test]
fn a_rule_is_read_with_small_typos() {
    for (text, expected) in [
        (
            "league blindfold acounts seperate",
            setting("blindfold", Rule::Accounts(Sharing::Separate)),
        ),
        (
            "league lonewolf account shard",
            setting("lonewolf", Rule::Accounts(Sharing::Shared)),
        ),
        (
            "league lonewolf unlinkng forbiden",
            setting("lonewolf", Rule::Unlinking(Unlinking::Forbidden)),
        ),
    ] {
        assert_eq!(parse(text), Some(expected), "{text}");
    }
}

#[test]
fn league_rules_lists_them() {
    for text in ["league rules", "League Rules"] {
        assert_eq!(parse(text), Some(Action::List), "{text}");
    }
}

#[test]
fn a_league_command_missing_a_part_is_a_mistake() {
    for text in [
        "league",
        "league blindfold",
        "league blindfold accounts",
        "league accounts separate",
        "league blindfold accounts maybe",
        "league blindfold unlinking separate",
        "league blindfold colours separate",
    ] {
        assert_eq!(parse(text), Some(Action::Mistake), "{text}");
    }
}

#[test]
fn other_messages_are_left_to_other_commands() {
    for text in [
        "",
        "link",
        "registration list",
        "tell me when a game starts",
        "leave me alone",
        "leage rules",
        "leagues rules",
    ] {
        assert_eq!(parse(text), None, "{text}");
    }
    assert_eq!(parse("help"), Some(Action::Help(Help::Contents)));
}

#[test]
fn leagues_lists_the_leagues_and_help_tells_leagues_from_league() {
    assert_eq!(parse("Leagues"), Some(Action::Leagues));
    assert_eq!(
        parse("help leagues"),
        Some(Action::Help(Help::Page(Page::Leagues)))
    );
    assert_eq!(
        parse("help league"),
        Some(Action::Help(Help::Page(Page::Rules)))
    );
}
