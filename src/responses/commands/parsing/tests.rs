use super::*;
use crate::chat::{ChannelId, ChannelName, ChatUserId, FullName, MessageId, TopicName};
use crate::commands::Help;
use crate::responses::link::{Link, LinkedChannel};

const LINK: &str =
    "https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/games/near/1234";

fn site() -> Url {
    Url::parse("https://chess.zulipchat.example.com").unwrap()
}

fn command(text: &str) -> Action {
    parse(text, &site()).unwrap_or_else(|| panic!("{text:?} is not a response command"))
}

fn phrase(text: &str) -> Phrase {
    Phrase::try_new(text).unwrap()
}

#[test]
fn only_help_and_response_commands_are_recognized() {
    assert_eq!(parse("help", &site()), Some(Action::Help(Help::Contents)));
    assert_eq!(
        parse("tell me when a-game-starts in classical", &site()),
        None
    );
    assert_eq!(parse("subscription list", &site()), None);
}

fn add(phrase_text: &str, matching: Matching) -> Action {
    Action::Add(Draft {
        phrase: phrase(phrase_text),
        matching,
        extent: Extent::Anywhere,
        tagging: Tagging::Optional,
        bot: None,
        link: Link::Message(MessageId(1234)),
        places: Vec::new(),
    })
}

#[test]
fn add_takes_a_quoted_phrase_and_a_message_link() {
    assert_eq!(
        command(&format!(r#"response add "Good Game" {LINK}"#)),
        add("Good Game", Matching::AnyCase)
    );
    assert_eq!(
        command(&format!(r#"Response ADD "good   game"   {LINK} "#)),
        add("good game", Matching::AnyCase)
    );
    assert_eq!(
        command(&format!("responses add \u{201c}good game\u{201d} {LINK}")),
        add("good game", Matching::AnyCase)
    );
}

#[test]
fn add_with_exact_before_the_phrase_matches_only_its_case() {
    assert_eq!(
        command(&format!(r#"response add exact "GG" {LINK}"#)),
        add("GG", Matching::ExactCase)
    );
    assert_eq!(
        command(&format!(r#"response add Exact   "GG" {LINK}"#)),
        add("GG", Matching::ExactCase)
    );
    assert_eq!(
        command(&format!(r#"response add "exact" {LINK}"#)),
        add("exact", Matching::AnyCase)
    );
    assert_eq!(
        command(&format!("response add exact gg {LINK}")),
        Action::Mistake(Mistake::Add)
    );
    assert_eq!(
        command(&format!(r#"response add exactly "GG" {LINK}"#)),
        Action::Mistake(Mistake::Add)
    );
}

#[test]
fn add_takes_its_options_in_any_order_each_once_before_the_tag() {
    let all = Action::Add(Draft {
        phrase: phrase("ELO"),
        matching: Matching::ExactCase,
        extent: Extent::WholeMessage,
        tagging: Tagging::Required,
        bot: Some(BotTag::Named(FullName::try_new("Tips Bot").unwrap())),
        link: Link::Message(MessageId(1234)),
        places: Vec::new(),
    });
    for text in [
        format!(r#"response add exact-case whole-message when-tagged @**Tips Bot** "ELO" {LINK}"#),
        format!(r#"response add When-Tagged Whole-Message EXACT-CASE @**Tips Bot** "ELO" {LINK}"#),
        format!(r#"response add whole-message when-tagged exact @**Tips Bot** "ELO" {LINK}"#),
    ] {
        assert_eq!(command(&text), all, "{text}");
    }
    for text in [
        format!(r#"response add exact-case exact "ELO" {LINK}"#),
        format!(r#"response add whole-message whole-message "ELO" {LINK}"#),
        format!(r#"response add when-tagged when-tagged "ELO" {LINK}"#),
        format!(r#"response add @**Tips Bot** exact-case "ELO" {LINK}"#),
    ] {
        assert_eq!(command(&text), Action::Mistake(Mistake::Add), "{text}");
    }
}

#[test]
fn add_with_a_tagged_bot_before_the_phrase_answers_as_that_bot() {
    let as_bot = Action::Add(Draft {
        phrase: phrase("GG"),
        matching: Matching::ExactCase,
        extent: Extent::Anywhere,
        tagging: Tagging::Optional,
        bot: Some(BotTag::User(ChatUserId(12))),
        link: Link::Message(MessageId(1234)),
        places: Vec::new(),
    });
    assert_eq!(
        command(&format!(
            r#"response add exact @**Tips Bot|12** "GG" {LINK}"#
        )),
        as_bot
    );
    assert_eq!(
        command(&format!(
            r#"response add exact @_**Tips Bot|12** "GG" {LINK}"#
        )),
        as_bot
    );
}

#[test]
fn add_with_a_bot_tagged_by_name_alone_answers_as_the_bot_of_that_name() {
    let as_named = Action::Add(Draft {
        phrase: phrase("GG"),
        matching: Matching::AnyCase,
        extent: Extent::Anywhere,
        tagging: Tagging::Optional,
        bot: Some(BotTag::Named(FullName::try_new("Tips Bot").unwrap())),
        link: Link::Message(MessageId(1234)),
        places: Vec::new(),
    });
    assert_eq!(
        command(&format!(r#"response add @**Tips Bot** "GG" {LINK}"#)),
        as_named
    );
    assert_eq!(
        command(&format!(r#"response add @_**Tips Bot** "GG" {LINK}"#)),
        as_named
    );
    for text in [
        format!(r#"response add @**** "GG" {LINK}"#),
        format!(r#"response add @**all** "GG" {LINK}"#),
    ] {
        assert_eq!(command(&text), Action::Mistake(Mistake::Bot), "{text}");
    }
}

#[test]
fn add_takes_places_after_in_once_the_source_link_ends() {
    let named = |name: &str| LinkedChannel::Named(ChannelName::try_new(name).unwrap());
    let topic = |name: &str| TopicName::try_new(name).unwrap();
    assert_eq!(
        command(
            r#"response add "gg" #**chess club>the rules** IN #**chess club** #**chess club>the openings** https://chess.zulipchat.example.com/#narrow/channel/9-lounge"#
        ),
        Action::Add(Draft {
            phrase: phrase("gg"),
            matching: Matching::AnyCase,
            extent: Extent::Anywhere,
            tagging: Tagging::Optional,
            bot: None,
            link: Link::Topic {
                channel: named("chess club"),
                topic: topic("the rules"),
            },
            places: vec![
                Link::Channel(named("chess club")),
                Link::Topic {
                    channel: named("chess club"),
                    topic: topic("the openings"),
                },
                Link::Channel(LinkedChannel::Id(ChannelId(9))),
            ],
        })
    );
    for text in [
        format!(r#"response add "gg" {LINK} in"#),
        format!(r#"response add "gg" {LINK} #**chess**"#),
    ] {
        assert_eq!(command(&text), Action::Mistake(Mistake::Add), "{text}");
    }
    assert_eq!(
        command(&format!(r#"response add "gg" {LINK} in {LINK}"#)),
        Action::Mistake(Mistake::Link(LinkMistake::NotAPlace))
    );
    assert_eq!(
        command(r#"response add "gg" #**chess**"#),
        Action::Mistake(Mistake::Link(LinkMistake::NotALink))
    );
}

#[test]
fn add_takes_markdown_links_whose_labels_have_spaces() {
    assert_eq!(
        command(
            "response add \"gg\" [#chess > rules @ \u{1f4ac}](https://chess.zulipchat.example.com/#narrow/channel/7-chess/topic/rules/near/1234) in [#chess*club](https://chess.zulipchat.example.com/#narrow/channel/9-chess*club)"
        ),
        Action::Add(Draft {
            phrase: phrase("gg"),
            matching: Matching::AnyCase,
            extent: Extent::Anywhere,
            tagging: Tagging::Optional,
            bot: None,
            link: Link::Message(MessageId(1234)),
            places: vec![Link::Channel(LinkedChannel::Id(ChannelId(9)))],
        })
    );
}

#[test]
fn add_without_quotes_or_a_link_is_a_mistake() {
    assert_eq!(
        command(&format!("response add gg {LINK}")),
        Action::Mistake(Mistake::Add)
    );
    assert_eq!(
        command(r#"response add "gg""#),
        Action::Mistake(Mistake::Add)
    );
    assert_eq!(
        command(&format!(r#"response add "gg {LINK}"#)),
        Action::Mistake(Mistake::Add)
    );
    assert_eq!(
        command(&format!(r#"response add "  " {LINK}"#)),
        Action::Mistake(Mistake::EmptyPhrase)
    );
}

#[test]
fn add_reports_what_is_wrong_with_the_link() {
    assert_eq!(
        command(r#"response add "gg" https://other.zulipchat.example.com/#narrow/near/1"#),
        Action::Mistake(Mistake::Link(LinkMistake::OtherSite))
    );
    assert_eq!(
        command(r#"response add "gg" lichess.org"#),
        Action::Mistake(Mistake::Link(LinkMistake::NotALink))
    );
}

#[test]
fn list_takes_an_optional_quoted_phrase() {
    assert_eq!(command("response list"), Action::List(None));
    assert_eq!(
        command(r#"response list "GG""#),
        Action::List(Some(phrase("GG")))
    );
    assert_eq!(command("response list gg"), Action::Mistake(Mistake::List));
    assert_eq!(
        command(r#"response list "gg" extra"#),
        Action::Mistake(Mistake::List)
    );
}

#[test]
fn remove_takes_an_id() {
    assert_eq!(command("response remove 7"), Action::Remove(ResponseId(7)));
    assert_eq!(command("response remove #7"), Action::Remove(ResponseId(7)));
    assert_eq!(
        command("response remove gg"),
        Action::Mistake(Mistake::Remove)
    );
    assert_eq!(command("response remove"), Action::Mistake(Mistake::Remove));
}

#[test]
fn response_alone_or_with_help_asks_for_help() {
    assert_eq!(command("response"), Action::ResponseHelp);
    assert_eq!(command("response help"), Action::ResponseHelp);
    assert_eq!(
        command("response forget 7"),
        Action::Mistake(Mistake::Unknown)
    );
}
