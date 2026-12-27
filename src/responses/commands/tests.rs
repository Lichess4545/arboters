use std::sync::atomic::{AtomicU64, Ordering};

use sqlx::PgPool;

use super::*;
use crate::chat::{
    ChannelId, ChannelName, ChatUserId, CommandText, Conversation, FullName, Revision, Role,
    TopicName,
};
use crate::commands::UNRECOGNIZED;
use crate::responses::PostgresResponses;
use crate::responses::Tagged;
use crate::responses::testing::{KnownBots, KnownChat};
use crate::testing::{StartedCommands, commands};

const MEMBER: ChatUserId = ChatUserId(10);
const MODERATOR: ChatUserId = ChatUserId(11);
const SITE: &str = "https://chess.zulipchat.example.com";
const GOOD_GAME: MessageId = MessageId(1234);
const WELL_PLAYED: MessageId = MessageId(1235);
const HIDDEN: MessageId = MessageId(999);
const CHESS: ChannelId = ChannelId(7);

struct Bot {
    commands: StartedCommands,
    responses: PostgresResponses,
    chat: KnownChat,
    next_id: AtomicU64,
}

fn link_to(id: MessageId) -> String {
    format!("{SITE}/#narrow/channel/7-chess/topic/games/near/{}", id.0)
}

fn topic_link(name: &str) -> String {
    format!("{SITE}/#narrow/channel/7-chess/topic/{name}/with/1240")
}

fn topic_in_chess(name: &str) -> Source {
    Source::Topic(ChannelTopic {
        channel: CHESS,
        name: TopicName::try_new(name).unwrap(),
    })
}

fn dm_to(user_id: ChatUserId) -> Conversation {
    Conversation::Direct { user_id }
}

fn games_topic() -> Conversation {
    Conversation::Topic {
        channel: ChannelName::try_new("chess").unwrap(),
        topic: TopicName::try_new("games").unwrap(),
    }
}

impl Bot {
    fn start(pool: PgPool) -> Self {
        let responses = PostgresResponses::new(pool.clone());
        let messages = KnownChat::default();
        let bots = KnownBots::default()
            .with_tagged(
                ChatUserId(12),
                Tagged::Bot(BotName::try_new("tips").unwrap()),
            )
            .with_tagged(ChatUserId(14), Tagged::SigningIn)
            .with_named("Tips Bot", Tagged::Bot(BotName::try_new("tips").unwrap()))
            .with_named("Arboters", Tagged::MainBot);
        messages.message(GOOD_GAME, "Good game!");
        messages.message(WELL_PLAYED, "Well played!\n\nSee you next round.");
        messages.channel("chess", CHESS);
        messages.topic(
            CHESS,
            "rules",
            &["Read the rules.", "The rules are pinned."],
        );
        messages.topic(CHESS, "empty", &[]);
        let (_, listener) = ResponseCommands::new(
            responses.clone(),
            messages.clone(),
            bots,
            Url::parse(SITE).unwrap(),
            &Config::default(),
        )
        .listen();
        Self {
            commands: commands(vec![listener], pool),
            responses,
            chat: messages,
            next_id: AtomicU64::new(1),
        }
    }

    async fn hear(
        &self,
        sender: ChatUserId,
        role: Role,
        reply_to: Conversation,
        text: &str,
    ) -> String {
        let id = MessageId(self.next_id.fetch_add(1, Ordering::Relaxed));
        self.hear_as(id, Revision::Original, sender, role, reply_to, text)
            .await
    }

    async fn hear_as(
        &self,
        id: MessageId,
        revision: Revision,
        sender: ChatUserId,
        role: Role,
        reply_to: Conversation,
        text: &str,
    ) -> String {
        self.commands
            .ask(IncomingMessage {
                id,
                revision,
                sender,
                sender_name: FullName::try_new("Member").unwrap(),
                role,
                reply_to,
                text: CommandText::new(text),
            })
            .await
            .unwrap()
            .markdown()
            .to_owned()
    }

    async fn moderator_says(&self, text: &str) -> String {
        self.hear(MODERATOR, Role::Moderator, dm_to(MODERATOR), text)
            .await
    }

    async fn moderator_edits_last(&self, text: &str) -> String {
        let id = MessageId(self.next_id.load(Ordering::Relaxed) - 1);
        self.hear_as(
            id,
            Revision::Edited,
            MODERATOR,
            Role::Moderator,
            dm_to(MODERATOR),
            text,
        )
        .await
    }

    async fn saved(&self) -> Vec<Response> {
        self.responses.list(None).await.unwrap()
    }
}

#[sqlx::test]
async fn a_moderator_adds_a_response_from_a_message_link(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(r#"response add "GG" {}"#, link_to(GOOD_GAME)))
        .await;

    let saved = bot.saved().await;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].phrase.as_str(), "GG");
    assert_eq!(saved[0].matching, Matching::AnyCase);
    assert_eq!(saved[0].source, Source::Message(GOOD_GAME));
    assert_eq!(
        reply,
        format!("Response `{}` answers `GG` with `Good game!`.", saved[0].id)
    );
}

#[sqlx::test]
async fn a_moderator_adds_a_response_to_a_phrase_in_its_exact_case(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(
            r#"response add exact-case "GG" {}"#,
            link_to(GOOD_GAME)
        ))
        .await;

    let saved = bot.saved().await;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].phrase.as_str(), "GG");
    assert_eq!(saved[0].matching, Matching::ExactCase);
    assert_eq!(
        reply,
        format!(
            "Response `{}` answers `GG` (exact-case) with `Good game!`.",
            saved[0].id
        )
    );
}

#[sqlx::test]
async fn an_add_edited_to_exact_keeps_its_response_and_makes_it_exact(pool: PgPool) {
    let bot = Bot::start(pool);
    bot.moderator_says(&format!(r#"response add "GG" {}"#, link_to(GOOD_GAME)))
        .await;
    let earlier = bot.saved().await[0].id;

    let reply = bot
        .moderator_edits_last(&format!(
            r#"response add exact-case "GG" {}"#,
            link_to(GOOD_GAME)
        ))
        .await;

    let saved = bot.saved().await;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].id, earlier);
    assert_eq!(saved[0].matching, Matching::ExactCase);
    assert_eq!(
        reply,
        format!("Response `{earlier}` answers `GG` (exact-case) with `Good game!`.")
    );
}

#[sqlx::test]
async fn a_moderator_adds_a_response_from_a_link_zulip_formatted_while_pasting(pool: PgPool) {
    let bot = Bot::start(pool);

    bot.hear(
        MODERATOR,
        Role::Administrator,
        games_topic(),
        &format!(r#"response add "gg" #**chess>games@{}**"#, GOOD_GAME.0),
    )
    .await;

    assert_eq!(bot.saved().await[0].source, Source::Message(GOOD_GAME));
}

#[sqlx::test]
async fn an_edited_add_replaces_the_response_its_earlier_version_added(pool: PgPool) {
    let bot = Bot::start(pool);
    bot.moderator_says(&format!(r#"response add "gp" {}"#, link_to(GOOD_GAME)))
        .await;
    let earlier = bot.saved().await[0].id;

    let reply = bot
        .moderator_edits_last(&format!(r#"response add "gg" {}"#, link_to(GOOD_GAME)))
        .await;

    let saved = bot.saved().await;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].phrase.as_str(), "gg");
    assert_eq!(
        reply,
        format!(
            "Response `{}` answers `gg` with `Good game!`. It replaces response `{earlier}`.",
            saved[0].id
        )
    );
}

#[sqlx::test]
async fn a_moderator_adds_a_response_from_a_topic_link_and_i_subscribe_to_its_channel(
    pool: PgPool,
) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(r#"response add "rules" {}"#, topic_link("rules")))
        .await;

    let saved = bot.saved().await;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].source, topic_in_chess("rules"));
    assert_eq!(bot.chat.subscribed(), [CHESS]);
    assert_eq!(
        reply,
        format!(
            "Response `{}` answers `rules` with any message in {SITE}/#narrow/channel/7/topic/rules.",
            saved[0].id
        )
    );
}

#[sqlx::test]
async fn a_topic_link_zulip_formatted_while_pasting_finds_its_channel_by_name(pool: PgPool) {
    let bot = Bot::start(pool);

    bot.moderator_says(r#"response add "rules" #**chess>rules**"#)
        .await;

    assert_eq!(bot.saved().await[0].source, topic_in_chess("rules"));
}

#[sqlx::test]
async fn a_topic_the_bot_cannot_join_or_read_or_that_has_no_messages_is_refused(pool: PgPool) {
    let bot = Bot::start(pool);

    for link in [
        topic_link("empty"),
        topic_link("missing"),
        "#**secret>rules**".to_owned(),
        format!("{SITE}/#narrow/channel/99-secret/topic/rules"),
    ] {
        let reply = bot
            .moderator_says(&format!(r#"response add "rules" {link}"#))
            .await;

        assert_eq!(
            reply,
            "I can't read any messages in that topic. It may be empty or renamed, or it may be in a private channel that I can't join.",
            "{link}"
        );
    }
    assert_eq!(bot.saved().await, []);
}

#[sqlx::test]
async fn a_moderator_lists_responses_with_their_ids_phrases_and_links(pool: PgPool) {
    let bot = Bot::start(pool);
    bot.moderator_says(&format!(r#"response add "gg" {}"#, link_to(GOOD_GAME)))
        .await;
    bot.moderator_says(&format!(
        r#"response add exact-case "GG" {}"#,
        topic_link("rules")
    ))
    .await;
    bot.moderator_says(&format!(r#"response add "wp" {}"#, link_to(WELL_PLAYED)))
        .await;
    let ids: Vec<ResponseId> = bot
        .saved()
        .await
        .iter()
        .map(|response| response.id)
        .collect();

    let everything = bot.moderator_says("response list").await;
    let one_phrase = bot.moderator_says(r#"response list "Gg""#).await;
    let nothing = bot.moderator_says(r#"response list "rules""#).await;

    assert_eq!(
        everything,
        format!(
            "Saved responses:\n- `{}` `gg`: {SITE}/#narrow/id/1234\n- `{}` `GG` (exact-case): {SITE}/#narrow/channel/7/topic/rules\n- `{}` `wp`: {SITE}/#narrow/id/1235",
            ids[0], ids[1], ids[2]
        )
    );
    assert_eq!(
        one_phrase,
        format!(
            "Saved responses:\n- `{}` `gg`: {SITE}/#narrow/id/1234\n- `{}` `GG` (exact-case): {SITE}/#narrow/channel/7/topic/rules",
            ids[0], ids[1]
        )
    );
    assert_eq!(nothing, "There are no saved responses to `rules`.");
}

#[sqlx::test]
async fn a_response_a_moderator_tags_a_bot_in_is_answered_and_listed_as_that_bot(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(
            r#"response add exact-case @**Tips Bot|12** "GG" {}"#,
            link_to(GOOD_GAME)
        ))
        .await;
    let listed = bot.moderator_says("response list").await;

    let saved = bot.saved().await;
    assert_eq!(saved[0].bot, Some(BotName::try_new("tips").unwrap()));
    assert_eq!(
        reply,
        format!(
            "Response `{}` answers `GG` (exact-case) with `Good game!` as puppet bot `tips`.",
            saved[0].id
        )
    );
    assert_eq!(
        listed,
        format!(
            "Saved responses:\n- `{}` `GG` (exact-case) as puppet bot `tips`: {SITE}/#narrow/id/1234",
            saved[0].id
        )
    );
}

#[sqlx::test]
async fn a_bot_tagged_by_its_name_alone_answers(pool: PgPool) {
    let bot = Bot::start(pool);

    bot.moderator_says(&format!(
        r#"response add @**Tips Bot** "GG" {}"#,
        link_to(GOOD_GAME)
    ))
    .await;
    let refused = bot
        .moderator_says(&format!(
            r#"response add @**Member** "gg" {}"#,
            link_to(GOOD_GAME)
        ))
        .await;

    let saved = bot.saved().await;
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].bot, Some(BotName::try_new("tips").unwrap()));
    assert_eq!(
        refused,
        "@_**Member** is not one of my puppet bots. Tag one of them, or leave the tag out and I respond myself."
    );
}

#[sqlx::test]
async fn a_response_kept_to_places_says_where_it_answers(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(
            r#"response add "gg" {} in #**chess** {SITE}/#narrow/channel/7-chess/topic/the.20openings"#,
            link_to(GOOD_GAME)
        ))
        .await;
    let listed = bot.moderator_says("response list").await;

    let saved = bot.saved().await;
    let only_in = format!(
        ", only in {SITE}/#narrow/channel/7, {SITE}/#narrow/channel/7/topic/the.20openings"
    );
    assert_eq!(
        reply,
        format!(
            "Response `{}` answers `gg` with `Good game!`{only_in}.",
            saved[0].id
        )
    );
    assert_eq!(
        listed,
        format!(
            "Saved responses:\n- `{}` `gg`: {SITE}/#narrow/id/1234{only_in}",
            saved[0].id
        )
    );
    assert_eq!(bot.chat.subscribed(), [CHESS, CHESS]);
}

#[sqlx::test]
async fn a_place_in_a_channel_the_bot_cannot_find_or_join_is_refused(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(r#"response add "gg" #**chess>rules** in #**chess>openings** #**secret**"#)
        .await;

    assert_eq!(bot.saved().await, []);
    assert_eq!(reply, UNKNOWN_PLACE);
}

#[sqlx::test]
async fn a_tagged_user_who_is_not_a_response_bot_is_refused(pool: PgPool) {
    let bot = Bot::start(pool);

    for (tag, shown) in [
        ("@**Member|10**", "@_**|10**"),
        ("@**Arboters**", "@_**Arboters**"),
    ] {
        let reply = bot
            .moderator_says(&format!(
                r#"response add {tag} "gg" {}"#,
                link_to(GOOD_GAME)
            ))
            .await;

        assert_eq!(
            reply,
            format!(
                "{shown} is not one of my puppet bots. Tag one of them, or leave the tag out and I respond myself."
            )
        );
    }
    assert_eq!(bot.saved().await, []);
}

#[sqlx::test]
async fn a_tagged_bot_is_refused_for_now_while_response_bots_sign_in(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(
            r#"response add @**Newer Bot|14** "gg" {}"#,
            link_to(GOOD_GAME)
        ))
        .await;

    assert_eq!(bot.saved().await, []);
    assert_eq!(reply, SIGNING_IN);
}

#[sqlx::test]
async fn a_moderator_removes_a_response(pool: PgPool) {
    let bot = Bot::start(pool);
    bot.moderator_says(&format!(r#"response add "gg" {}"#, link_to(GOOD_GAME)))
        .await;
    let id = bot.saved().await[0].id;

    let removed = bot.moderator_says(&format!("response remove {id}")).await;
    let again = bot.moderator_says(&format!("response remove {id}")).await;

    assert_eq!(bot.saved().await, []);
    assert_eq!(removed, format!("Removed response `{id}`."));
    assert_eq!(
        again,
        format!("There is no response `{id}`. Use `response list` to see the ids.")
    );
}

#[sqlx::test]
async fn a_member_is_refused_every_response_command(pool: PgPool) {
    let bot = Bot::start(pool);

    for command in [
        format!(r#"response add "gg" {}"#, link_to(GOOD_GAME)),
        "response list".to_owned(),
        "response remove 1".to_owned(),
        "response help".to_owned(),
    ] {
        let answer = bot
            .hear(MEMBER, Role::Member, dm_to(MEMBER), &command)
            .await;

        assert_eq!(answer, REFUSAL);
    }
    assert_eq!(bot.saved().await, []);
}

#[sqlx::test]
async fn help_shows_the_response_commands_to_moderators_only(pool: PgPool) {
    let bot = Bot::start(pool);

    let member = bot
        .hear(MEMBER, Role::Member, dm_to(MEMBER), "help response")
        .await;
    let contents = bot.moderator_says("help").await;
    let page = bot.moderator_says("help responses").await;

    assert_eq!(member, UNRECOGNIZED);
    assert!(contents.contains("- `response`: "), "{contents}");
    assert!(page.starts_with("**Responses**"), "{page}");
    assert!(page.contains("I wait 5s"), "{page}");
    assert!(
        page.contains(" My puppet bots: @_**Tips Bot**.\n"),
        "{page}"
    );
}

#[sqlx::test]
async fn a_response_added_with_options_shows_them(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(
            r#"response add whole-message exact-case when-tagged "ELO" {}"#,
            link_to(GOOD_GAME)
        ))
        .await;
    let listed = bot.moderator_says("response list").await;

    let saved = bot.saved().await;
    assert_eq!(
        reply,
        format!(
            "Response `{}` answers `ELO` (exact-case, whole-message, when-tagged) with `Good game!`.",
            saved[0].id
        )
    );
    assert_eq!(
        listed,
        format!(
            "Saved responses:\n- `{}` `ELO` (exact-case, whole-message, when-tagged): {SITE}/#narrow/id/1234",
            saved[0].id
        )
    );
}

#[sqlx::test]
async fn a_link_to_another_site_is_refused(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(
            r#"response add "gg" https://other.zulipchat.example.com/#narrow/channel/7-chess/topic/games/near/{}"#,
            GOOD_GAME.0
        ))
        .await;

    assert_eq!(bot.saved().await, []);
    assert_eq!(
        reply,
        "That link is to another site. Link to a message or a topic on https://chess.zulipchat.example.com/."
    );
}

#[sqlx::test]
async fn a_message_the_bot_cannot_read_is_reported_plainly(pool: PgPool) {
    let bot = Bot::start(pool);

    let reply = bot
        .moderator_says(&format!(r#"response add "gg" {}"#, link_to(HIDDEN)))
        .await;

    assert_eq!(bot.saved().await, []);
    assert_eq!(
        reply,
        "I can't read that message. It may have been deleted, or it may be in a private channel that I am not subscribed to."
    );
}

#[sqlx::test]
async fn other_commands_are_unrecognized(pool: PgPool) {
    let bot = Bot::start(pool);

    let answer = bot
        .hear(
            MODERATOR,
            Role::Moderator,
            dm_to(MODERATOR),
            "subscription list",
        )
        .await;

    assert_eq!(answer, UNRECOGNIZED);
}
