use super::*;
use crate::heltour::league;
use crate::lichess::Variant;
use crate::testing::{tag, user_id};

fn league(tag_name: &str) -> League {
    League {
        tag: tag(tag_name),
        name: league::Name::try_new(tag_name).unwrap(),
        time_control: None,
        variant: Variant::Standard,
        rated: true,
    }
}

fn pairing(white: &str, black: &str) -> Pairing {
    Pairing {
        white: user_id(white),
        black: user_id(black),
    }
}

fn round(pairings: Vec<Pairing>) -> Round {
    Round {
        starts: None,
        ends: None,
        pairings,
    }
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

fn found(search: &Search<'_>) -> Vec<(String, String, String)> {
    let described = |found: &Match<'_>| {
        (
            found.league.tag.to_string(),
            found.pairing.white.to_string(),
            found.pairing.black.to_string(),
        )
    };
    match search {
        Search::One(found) => vec![described(found)],
        Search::Several(found) => found.iter().map(described).collect(),
        Search::Unpaired | Search::OnePlayer | Search::NoPlayer => Vec::new(),
    }
}

#[test]
fn the_pairing_of_two_named_players_is_found_in_any_case_and_either_order() {
    let lonewolf = league("lonewolf");
    let leagues = [LeagueRounds {
        league: &lonewolf,
        rounds: vec![round(vec![
            pairing("alice", "bob"),
            pairing("carol", "dave"),
        ])],
    }];

    for text in [
        "Alice v @Bob: wed 18:00",
        "bob vs alice, wed 18:00",
        "wed 18:00 (alice) (bob)",
    ] {
        assert_eq!(
            found(&search(&words(text), &leagues)),
            [("lonewolf".to_owned(), "alice".to_owned(), "bob".to_owned())],
            "{text}"
        );
    }
}

#[test]
fn named_players_who_are_not_paired_are_unpaired_and_fewer_than_two_are_counted() {
    let lonewolf = league("lonewolf");
    let leagues = [LeagueRounds {
        league: &lonewolf,
        rounds: vec![round(vec![
            pairing("alice", "bob"),
            pairing("carol", "dave"),
        ])],
    }];

    assert_eq!(
        search(&words("alice v carol wed 18:00"), &leagues),
        Search::Unpaired
    );
    assert_eq!(
        search(&words("alice v erin wed 18:00"), &leagues),
        Search::OnePlayer
    );
    assert_eq!(
        search(&words("good game everyone"), &leagues),
        Search::NoPlayer
    );
}

#[test]
fn a_pairing_in_two_leagues_or_two_pairings_named_are_several() {
    let lonewolf = league("lonewolf");
    let team4545 = league("team4545");
    let leagues = [
        LeagueRounds {
            league: &lonewolf,
            rounds: vec![round(vec![
                pairing("alice", "bob"),
                pairing("carol", "dave"),
            ])],
        },
        LeagueRounds {
            league: &team4545,
            rounds: vec![round(vec![pairing("bob", "alice")])],
        },
    ];

    assert_eq!(
        found(&search(&words("alice v bob wed 18:00"), &leagues)),
        [
            ("lonewolf".to_owned(), "alice".to_owned(), "bob".to_owned()),
            ("team4545".to_owned(), "bob".to_owned(), "alice".to_owned()),
        ]
    );
    assert_eq!(
        found(&search(
            &words("carol v dave and alice v bob"),
            &leagues[..1]
        )),
        [
            ("lonewolf".to_owned(), "alice".to_owned(), "bob".to_owned()),
            ("lonewolf".to_owned(), "carol".to_owned(), "dave".to_owned()),
        ]
    );
}

#[test]
fn the_words_left_without_the_players_are_the_time() {
    let alice_v_bob = pairing("alice", "bob");
    let words = words("@Alice: v bob, wed 18:00");

    assert_eq!(
        without_players(&words, plays_in(&alice_v_bob)),
        ["v", "wed", "18:00"]
    );
}

#[test]
fn a_players_pairings_are_the_ones_they_play_with_either_color() {
    let lonewolf = league("lonewolf");
    let leagues = [LeagueRounds {
        league: &lonewolf,
        rounds: vec![round(vec![
            pairing("alice", "bob"),
            pairing("carol", "dave"),
        ])],
    }];

    for (player, pairings) in [("bob", 1), ("carol", 1), ("erin", 0)] {
        assert_eq!(
            pairings_of(&user_id(player), &leagues).len(),
            pairings,
            "{player}"
        );
    }
}
