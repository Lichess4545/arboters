use super::*;
use crate::heltour::league;
use crate::lichess::{Clock, Variant};
use crate::testing::tag;

fn league(tag_name: &str, name: &str, minutes: u32) -> League {
    League {
        tag: tag(tag_name),
        name: league::Name::try_new(name).unwrap(),
        time_control: Some(Clock {
            initial_seconds: minutes * 60,
            increment_seconds: minutes,
        }),
        variant: Variant::Standard,
        rated: true,
    }
}

fn active() -> ActiveLeagues {
    ActiveLeagues {
        leagues: vec![
            league("team4545", "Team 4545 League", 45),
            league("lonewolf", "Lone Wolf", 30),
            league("chess960", "Chess960 League", 45),
        ],
    }
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn tags(leagues: &[&League]) -> Vec<String> {
    leagues
        .iter()
        .map(|league| league.tag.to_string())
        .collect()
}

#[test]
fn a_league_after_in_is_taken_out_of_the_words() {
    let active = active();
    for (text, leagues, rest) in [
        (
            "alice v bob wed 18:00 in lonewolf",
            vec!["lonewolf"],
            "alice v bob wed 18:00",
        ),
        (
            "alice v bob in Lone Wolf wed 18:00",
            vec!["lonewolf"],
            "alice v bob wed 18:00",
        ),
        (
            "alice v bob wed 18:00 in 45+45",
            vec!["team4545", "chess960"],
            "alice v bob wed 18:00",
        ),
        (
            "in team4545 alice v bob wed in 18:00",
            vec!["team4545"],
            "alice v bob wed in 18:00",
        ),
    ] {
        let named = named_in(&words(text), &active).unwrap();
        assert_eq!(tags(&named.leagues), leagues, "{text}");
        assert_eq!(named.rest, words(rest), "{text}");
    }
}

#[test]
fn words_without_a_league_after_in_name_none() {
    let active = active();
    for text in [
        "alice v bob wed 18:00",
        "alice v bob wed in the evening",
        "alice v bob in",
    ] {
        assert_eq!(named_in(&words(text), &active), None, "{text}");
    }
}

#[test]
fn a_topic_or_else_its_channel_names_leagues_by_whole_words() {
    let active = active();
    for (channel, topic, leagues) in [
        ("lonewolf-scheduling", "round 3", vec!["lonewolf"]),
        ("scheduling", "Team4545 round 3", vec!["team4545"]),
        ("lonewolf", "team4545", vec!["team4545"]),
        ("45+45 games", "general", vec!["team4545", "chess960"]),
        ("Lone Wolf", "general", vec!["lonewolf"]),
        ("lonewolfs", "general", vec![]),
        ("general", "chat", vec![]),
    ] {
        let named = named_by(
            &ChannelName::try_new(channel).unwrap(),
            &TopicName::try_new(topic).unwrap(),
            &active,
        );
        assert_eq!(tags(&named), leagues, "{channel} > {topic}");
    }
}
