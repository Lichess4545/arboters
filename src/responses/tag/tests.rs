use super::*;
use crate::responses::testing::KnownBots;

fn untagged(text: &str) -> Option<String> {
    let bots = KnownBots::default()
        .with_named("Arboters", Tagged::MainBot)
        .with_named("all", Tagged::MainBot);
    Heard::new(text, &bots).without_tags_of(None)
}

#[test]
fn a_user_mention_tags_the_bot_and_is_left_out_of_the_text() {
    assert_eq!(untagged("@**Arboters** gg"), Some(" gg".to_owned()));
    assert_eq!(untagged("gg @_**Arboters**!"), Some("gg !".to_owned()));
    assert_eq!(untagged("(@**Arboters**) gg"), Some("() gg".to_owned()));
}

#[test]
fn a_wildcard_a_group_or_a_mention_inside_a_word_does_not_tag_the_bot() {
    for text in [
        "@**all** gg",
        "@*Arboters* gg",
        "gg@**Arboters**",
        "@**Arbo*ters** gg",
    ] {
        assert_eq!(untagged(text), None, "{text}");
    }
}
