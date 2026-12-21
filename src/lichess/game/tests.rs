use super::*;

fn linked_in(text: &str) -> Option<String> {
    let lichess = Url::parse("https://lichess.org/").unwrap();
    GameId::first_linked_in(text, &lichess).map(|id| id.to_string())
}

#[test]
fn a_status_lichess_always_gives_a_winner_is_impossible_without_one() {
    for status in [
        StatusName::Mate,
        StatusName::Resign,
        StatusName::Cheat,
        StatusName::NoStart,
        StatusName::VariantEnd,
    ] {
        assert!(GameStatus::new(status, None).is_err(), "{status:?}");
    }
}

#[test]
fn a_status_lichess_never_gives_a_winner_is_impossible_with_one() {
    for status in [
        StatusName::Created,
        StatusName::Started,
        StatusName::Aborted,
        StatusName::Stalemate,
        StatusName::Draw,
        StatusName::InsufficientMaterialClaim,
    ] {
        assert!(
            GameStatus::new(status, Some(Color::White)).is_err(),
            "{status:?}"
        );
    }
}

#[test]
fn a_timeout_a_flag_or_an_unknown_finish_may_have_a_winner_or_not() {
    for status in [
        StatusName::Timeout,
        StatusName::Outoftime,
        StatusName::UnknownFinish,
    ] {
        for winner in [None, Some(Color::Black)] {
            assert!(
                GameStatus::new(status, winner).is_ok(),
                "{status:?} {winner:?}"
            );
        }
    }
}

#[test]
fn a_game_or_player_link_on_the_site_is_read_as_its_game_id() {
    for text in [
        "https://lichess.org/game/abcd1234",
        "https://lichess.org/game/abcd1234/black#31",
        "https://lichess.org/game/abcd1234wxyz",
        "here it is: <https://lichess.org/abcd1234>",
        "[our game](https://lichess.org/abcd1234/white)",
        "gg https://lichess.org/abcd1234 and https://lichess.org/zzzz9999",
    ] {
        assert_eq!(linked_in(text), Some("abcd1234".to_owned()), "{text}");
    }
}

#[test]
fn links_to_other_sites_or_other_pages_name_no_game() {
    for text in [
        "https://example.org/game/abcd1234",
        "https://lichess.org/@/alice",
        "https://lichess.org/tournament/abcd1234",
        "https://lichess.org/abc1234",
        "lichess.org/abcd1234",
    ] {
        assert_eq!(linked_in(text), None, "{text}");
    }
}
