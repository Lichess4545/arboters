use super::*;

fn linked_in(text: &str) -> Option<String> {
    let lichess = Url::parse("https://lichess.org/").unwrap();
    GameId::first_linked_in(text, &lichess).map(|id| id.to_string())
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
