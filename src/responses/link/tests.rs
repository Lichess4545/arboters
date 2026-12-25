use super::*;

const SITE: &str = "https://chess.zulipchat.example.com";

fn site() -> Url {
    Url::parse(SITE).unwrap()
}

fn read(text: &str) -> Result<Link, LinkMistake> {
    linked(text, &site())
}

const fn message(id: u64) -> Link {
    Link::Message(MessageId(id))
}

fn topic_in(channel: LinkedChannel, topic: &str) -> Link {
    Link::Topic {
        channel,
        topic: TopicName::try_new(topic).unwrap(),
    }
}

fn channel_named(name: &str) -> LinkedChannel {
    LinkedChannel::Named(ChannelName::try_new(name).unwrap())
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
fn a_topic_link_names_its_channel_by_id_and_its_topic() {
    let games = Ok(topic_in(LinkedChannel::Id(ChannelId(7)), "games"));
    assert_eq!(
        read("https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/games/with/1234"),
        games
    );
    assert_eq!(
        read("https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/games"),
        games
    );
    assert_eq!(
        read("https://chess.zulipchat.example.com/#narrow/channel/7/topic/games"),
        games
    );
}

#[test]
fn a_topic_link_decodes_the_topic_name() {
    assert_eq!(
        read(
            "https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/round.201.2E5.20.28open.29.20.E2.99.9F"
        ),
        Ok(topic_in(
            LinkedChannel::Id(ChannelId(7)),
            "round 1.5 (open) \u{265f}"
        ))
    );
}

#[test]
fn a_topic_link_from_an_older_zulip_version_may_name_its_channel() {
    assert_eq!(
        read("https://chess.zulipchat.example.com/#narrow/stream/chess.20club/topic/games"),
        Ok(topic_in(channel_named("chess club"), "games"))
    );
}

#[test]
fn a_topic_link_that_zulip_formatted_while_pasting_names_its_channel() {
    assert_eq!(
        read("#**chess club>meet at 5pm @ the hall**"),
        Ok(topic_in(
            channel_named("chess club"),
            "meet at 5pm @ the hall"
        ))
    );
}

#[test]
fn a_markdown_link_that_zulip_wrote_for_a_name_it_cannot_reference_reads_as_its_target() {
    assert_eq!(
        read("[#chess*club](https://chess.zulipchat.example.com/#narrow/channel/7-chess*club)"),
        Ok(Link::Channel(LinkedChannel::Id(ChannelId(7))))
    );
    assert_eq!(
        read(
            "[#chess > rules &#91;draft&#93;](https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/rules.20.5Bdraft.5D)"
        ),
        Ok(topic_in(LinkedChannel::Id(ChannelId(7)), "rules [draft]"))
    );
    assert_eq!(
        read(
            "[#chess > rules &#91;draft&#93; @ \u{1f4ac}](https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/rules.20.5Bdraft.5D/near/1234)"
        ),
        Ok(message(1234))
    );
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
fn links_that_name_no_message_topic_or_channel_are_refused() {
    for text in [
        "gg",
        "https://chess.zulipchat.example.com/",
        "https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/games/near/latest",
        "https://chess.zulipchat.example.com/#narrow/dm/10-alice/with/56",
    ] {
        assert_eq!(read(text), Err(LinkMistake::NotALink), "{text}");
    }
}

#[test]
fn a_link_to_a_topic_encodes_its_name_so_it_reads_back_as_the_same_topic() {
    let topic = ChannelTopic {
        channel: ChannelId(7),
        name: TopicName::try_new("round 1.5 (open) \u{265f}").unwrap(),
    };

    let link = topic_link(&topic, &site());

    assert_eq!(
        link.as_str(),
        "https://chess.zulipchat.example.com/#narrow/channel/7/topic/round.201.2E5.20.28open.29.20.E2.99.9F"
    );
    assert_eq!(
        read(link.as_str()),
        Ok(topic_in(
            LinkedChannel::Id(ChannelId(7)),
            "round 1.5 (open) \u{265f}"
        ))
    );
}

#[test]
fn a_link_to_a_message_narrows_to_its_id() {
    assert_eq!(
        link_to(&Source::Message(MessageId(1234)), &site()).as_str(),
        "https://chess.zulipchat.example.com/#narrow/id/1234"
    );
}

#[test]
fn a_channel_link_or_reference_names_a_channel() {
    assert_eq!(
        read("#**chess club**"),
        Ok(Link::Channel(channel_named("chess club")))
    );
    assert_eq!(
        read("https://chess.zulipchat.example.com/#narrow/channel/7-chess"),
        Ok(Link::Channel(LinkedChannel::Id(ChannelId(7))))
    );
}
