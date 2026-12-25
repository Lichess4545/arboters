use super::*;

const SITE: &str = "https://chess.zulipchat.example.com";

fn site() -> Url {
    Url::parse(SITE).unwrap()
}

fn read(text: &str) -> Result<Linked, LinkMistake> {
    linked(text, &site())
}

const fn message(id: u64) -> Linked {
    Linked::Message(MessageId(id))
}

#[test]
fn a_near_link_names_its_message() {
    assert_eq!(
        read("https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/games/near/1234"),
        Ok(message(1234))
    );
}

#[test]
fn links_from_older_zulip_versions_and_direct_messages_name_their_message() {
    assert_eq!(
        read("https://chess.zulipchat.example.com/#narrow/stream/7-chess/topic/games/near/55"),
        Ok(message(55))
    );
    assert_eq!(
        read("https://chess.zulipchat.example.com/#narrow/dm/10-alice/near/56"),
        Ok(message(56))
    );
}

#[test]
fn a_message_link_that_zulip_formatted_while_pasting_names_its_message() {
    assert_eq!(read("#**chess>games@1234**"), Ok(message(1234)));
    assert_eq!(read("#**chess>who @ where@77**"), Ok(message(77)));
}

#[test]
fn a_link_to_another_site_is_refused() {
    assert_eq!(
        read("https://other.zulipchat.example.com/#narrow/channel/7-chess/topic/games/near/1234"),
        Err(LinkMistake::OtherSite)
    );
    assert_eq!(
        read("http://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/games/near/1234"),
        Err(LinkMistake::OtherSite)
    );
}

#[test]
fn links_that_name_no_message_are_refused() {
    for text in [
        "gg",
        "https://chess.zulipchat.example.com/",
        "https://chess.zulipchat.example.com/#narrow/channel/7-chess",
        "https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/games/near/latest",
        "https://chess.zulipchat.example.com/#narrow/dm/10-alice/with/56",
        "#**chess**",
    ] {
        assert_eq!(read(text), Err(LinkMistake::NotALink), "{text}");
    }
}

#[test]
fn a_link_to_a_message_narrows_to_its_id() {
    assert_eq!(
        link_to(&Source::Message(MessageId(1234)), &site()).as_str(),
        "https://chess.zulipchat.example.com/#narrow/id/1234"
    );
}
