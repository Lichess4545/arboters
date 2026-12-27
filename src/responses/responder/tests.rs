use std::collections::BTreeSet;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use kameo::actor::Spawn;
use rand::SeedableRng;
use sqlx::PgPool;

use super::*;
use crate::chat::{
    ChannelId, ChannelName, ChannelTopic, ChatUserId, DeliveryError, MessageId, MessageText,
    TopicName,
};
use crate::responses::PostgresResponses;
use crate::responses::model::{NewResponse, Place, Source};
use crate::responses::phrase::{Extent, Matching, Phrase};
use crate::responses::tag::Tagging;
use crate::responses::testing::{KnownBots, KnownChat};
use crate::responses::{BotName, BotStanding, Tagged};

const SITE: &str = "https://chess.zulipchat.example.com";
const MAIN: ChatUserId = ChatUserId(1);
const MEMBER: ChatUserId = ChatUserId(10);
const TIPS: ChatUserId = ChatUserId(12);
const CHESS: ChannelId = ChannelId(1);
const LOUNGE: ChannelId = ChannelId(2);
const MODERATOR: ChatUserId = ChatUserId(11);
const RESPONSES_CHANNEL: ChannelId = ChannelId(9);

#[derive(Clone, Debug, Default)]
struct RecordingMessenger {
    deliveries: Arc<Mutex<Vec<(Conversation, OutgoingMessage)>>>,
}

impl Messenger for RecordingMessenger {
    fn send(
        &self,
        conversation: &Conversation,
        message: &OutgoingMessage,
    ) -> impl Future<Output = Result<(), DeliveryError>> + Send {
        self.deliveries
            .lock()
            .unwrap()
            .push((conversation.clone(), message.clone()));
        std::future::ready(Ok(()))
    }
}

#[derive(Debug, Default)]
struct FakeInbox;

impl Actor for FakeInbox {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        inbox: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(inbox))
    }
}

impl Message<Overhear> for FakeInbox {
    type Reply = ();

    fn handle(
        &mut self,
        _: Overhear,
        _: &mut Context<Self, Self::Reply>,
    ) -> impl Future<Output = ()> + Send {
        std::future::ready(())
    }
}

struct Chat {
    responder: ActorRef<Responder<PostgresResponses, RecordingMessenger, KnownBots, KnownChat>>,
    responses: PostgresResponses,
    messenger: RecordingMessenger,
    bots: KnownBots,
    known: KnownChat,
}

fn topic(channel: &str, topic: &str) -> Conversation {
    Conversation::Topic {
        channel: ChannelName::try_new(channel).unwrap(),
        topic: TopicName::try_new(topic).unwrap(),
    }
}

impl Chat {
    fn start(pool: PgPool, cooldown: Duration) -> Self {
        let responses = PostgresResponses::new(pool);
        let messenger = RecordingMessenger::default();
        let known = KnownChat::default();
        let bots = KnownBots::default()
            .with_tagged(TIPS, Tagged::Bot(BotName::try_new("tips").unwrap()))
            .with_tagged(MAIN, Tagged::MainBot)
            .with_named("Tips Bot", Tagged::Bot(BotName::try_new("tips").unwrap()))
            .with_named("Arboters", Tagged::MainBot)
            .with_standing("tips", BotStanding::SignedIn)
            .with_standing("slow", BotStanding::SigningIn);
        let inbox = FakeInbox::spawn(FakeInbox);
        let responder = Responder::spawn((
            Responder::new(
                responses.clone(),
                messenger.clone(),
                bots.clone(),
                known.clone(),
                Url::parse(SITE).unwrap(),
                &Config {
                    cooldown,
                    ..Config::default()
                },
                StdRng::seed_from_u64(4545),
            ),
            inbox.recipient(),
        ));
        Self {
            responder,
            responses,
            messenger,
            bots,
            known,
        }
    }

    async fn save_in(&self, places: Vec<Place>, phrase: &str, message: u64, markdown: &str) {
        self.known.message(MessageId(message), markdown);
        self.responses
            .add(NewResponse {
                phrase: Phrase::try_new(phrase).unwrap(),
                matching: Matching::AnyCase,
                extent: Extent::Anywhere,
                tagging: Tagging::Optional,
                source: Source::Message(MessageId(message)),
                bot: None,
                places,
                added_by: MODERATOR,
            })
            .await
            .unwrap();
    }

    async fn save_as(&self, bot: &str, phrase: &str, message: u64, markdown: &str) {
        self.known.message(MessageId(message), markdown);
        self.responses
            .add(NewResponse {
                phrase: Phrase::try_new(phrase).unwrap(),
                matching: Matching::AnyCase,
                extent: Extent::Anywhere,
                tagging: Tagging::Optional,
                source: Source::Message(MessageId(message)),
                bot: Some(BotName::try_new(bot).unwrap()),
                places: Vec::new(),
                added_by: MODERATOR,
            })
            .await
            .unwrap();
    }

    async fn save(&self, phrase: &str, message: u64, markdown: &str) {
        self.known.message(MessageId(message), markdown);
        self.save_linked(phrase, message).await;
    }

    async fn save_exact(&self, phrase: &str, message: u64, markdown: &str) {
        self.known.message(MessageId(message), markdown);
        self.register(
            phrase,
            Matching::ExactCase,
            Source::Message(MessageId(message)),
        )
        .await;
    }

    async fn save_whole_message(&self, phrase: &str, message: u64, markdown: &str) {
        self.known.message(MessageId(message), markdown);
        self.responses
            .add(NewResponse {
                phrase: Phrase::try_new(phrase).unwrap(),
                matching: Matching::AnyCase,
                extent: Extent::WholeMessage,
                tagging: Tagging::Optional,
                source: Source::Message(MessageId(message)),
                bot: None,
                places: Vec::new(),
                added_by: MODERATOR,
            })
            .await
            .unwrap();
    }

    async fn save_when_tagged(
        &self,
        bot: Option<&str>,
        extent: Extent,
        phrase: &str,
        markdown: &str,
    ) {
        self.known.message(MessageId(1), markdown);
        self.responses
            .add(NewResponse {
                phrase: Phrase::try_new(phrase).unwrap(),
                matching: Matching::AnyCase,
                extent,
                tagging: Tagging::Required,
                source: Source::Message(MessageId(1)),
                bot: bot.map(|bot| BotName::try_new(bot).unwrap()),
                places: Vec::new(),
                added_by: MODERATOR,
            })
            .await
            .unwrap();
    }

    async fn save_linked(&self, phrase: &str, message: u64) {
        self.register(
            phrase,
            Matching::AnyCase,
            Source::Message(MessageId(message)),
        )
        .await;
    }

    async fn save_topic(&self, phrase: &str, topic: &str, messages: &[&str]) {
        self.known.topic(RESPONSES_CHANNEL, topic, messages);
        self.register(
            phrase,
            Matching::AnyCase,
            Source::Topic(ChannelTopic {
                channel: RESPONSES_CHANNEL,
                name: TopicName::try_new(topic).unwrap(),
            }),
        )
        .await;
    }

    async fn register(&self, phrase: &str, matching: Matching, source: Source) {
        self.responses
            .add(NewResponse {
                phrase: Phrase::try_new(phrase).unwrap(),
                matching,
                extent: Extent::Anywhere,
                tagging: Tagging::Optional,
                source,
                bot: None,
                places: Vec::new(),
                added_by: MODERATOR,
            })
            .await
            .unwrap();
    }

    async fn say(&self, channel: &str, topic: &str, text: &str) {
        self.hear(MEMBER, CHESS, channel, topic, text).await;
    }

    async fn say_from(&self, sender: ChatUserId, channel: &str, topic: &str, text: &str) {
        self.hear(sender, CHESS, channel, topic, text).await;
    }

    async fn say_in(&self, channel_id: ChannelId, channel: &str, topic: &str, text: &str) {
        self.hear(MEMBER, channel_id, channel, topic, text).await;
    }

    async fn hear(
        &self,
        sender: ChatUserId,
        channel_id: ChannelId,
        channel: &str,
        topic: &str,
        text: &str,
    ) {
        self.responder
            .ask(OverheardMessage {
                sender,
                channel_id,
                channel: ChannelName::try_new(channel).unwrap(),
                topic: TopicName::try_new(topic).unwrap(),
                text: MessageText::new(text.to_owned()),
            })
            .await
            .unwrap();
    }

    fn replies(&self) -> Vec<(Conversation, String)> {
        self.messenger
            .deliveries
            .lock()
            .unwrap()
            .iter()
            .map(|(conversation, message)| (conversation.clone(), message.markdown().to_owned()))
            .collect()
    }
}

#[sqlx::test]
async fn a_phrase_in_a_channel_message_is_answered_in_the_same_topic(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save("gg", 1, "Good game!").await;

    chat.say("chess", "games", "That was close. GG!").await;

    assert_eq!(
        chat.replies(),
        [(topic("chess", "games"), "Good game!".to_owned())]
    );
}

#[sqlx::test]
async fn a_message_without_any_phrase_as_whole_words_is_not_answered(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save("gg", 1, "Good game!").await;

    chat.say("chess", "games", "I like eggs").await;

    assert_eq!(chat.replies(), []);
}

#[sqlx::test]
async fn each_phrase_in_a_message_is_answered(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save("gg", 1, "Good game!").await;
    chat.save("rules", 2, "Read the rules.").await;

    chat.say("chess", "games", "gg, and what are the rules")
        .await;

    let answers: BTreeSet<String> = chat.replies().into_iter().map(|(_, text)| text).collect();
    assert_eq!(
        answers,
        BTreeSet::from(["Good game!".to_owned(), "Read the rules.".to_owned()])
    );
}

#[sqlx::test]
async fn every_message_of_a_phrase_s_topics_and_messages_is_an_option(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save("gg", 1, "Good game!").await;
    chat.save_topic("gg", "good games", &["Well played!", "GG WP!"])
        .await;

    for _ in 0..30 {
        chat.say("chess", "games", "gg").await;
    }

    let answers: BTreeSet<String> = chat.replies().into_iter().map(|(_, text)| text).collect();
    assert_eq!(
        answers,
        BTreeSet::from([
            "Good game!".to_owned(),
            "Well played!".to_owned(),
            "GG WP!".to_owned()
        ])
    );
}

#[sqlx::test]
async fn a_response_is_read_when_its_phrase_fires(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save("gg", 1, "Good game!").await;
    chat.save_topic("rules", "rules", &["Read the rules."])
        .await;

    chat.known.message(MessageId(1), "Good game, everyone!");
    chat.known
        .topic(RESPONSES_CHANNEL, "rules", &["The rules are pinned."]);
    chat.say("chess", "games", "gg, and what are the rules")
        .await;

    let answers: BTreeSet<String> = chat.replies().into_iter().map(|(_, text)| text).collect();
    assert_eq!(
        answers,
        BTreeSet::from([
            "Good game, everyone!".to_owned(),
            "The rules are pinned.".to_owned()
        ])
    );
}

#[sqlx::test]
async fn a_message_or_topic_that_cannot_be_read_is_left_out_and_reported_once(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_topic("gg", "emptied", &[]).await;
    chat.save("gg", 1, "Good game!").await;
    let emptied = chat.responses.list(None).await.unwrap()[0].id;

    for _ in 0..3 {
        chat.say("chess", "games", "gg").await;
    }

    let good_game = (topic("chess", "games"), "Good game!".to_owned());
    assert_eq!(
        chat.replies(),
        [
            (
                topic("chess", "chessters - log"),
                format!(
                    "Response `{emptied}` `gg` has nothing I can read at {SITE}/#narrow/channel/9/topic/emptied, so it is left out. Its message may have been deleted, or its topic emptied or moved to a channel I am not in. Add it again with a new link."
                )
            ),
            good_game.clone(),
            good_game.clone(),
            good_game,
        ]
    );
}

#[sqlx::test]
async fn a_response_kept_to_places_answers_only_in_those_channels_and_topics(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    let openings = Place::Topic(ChannelTopic {
        channel: CHESS,
        name: TopicName::try_new("Openings").unwrap(),
    });
    chat.save_in(
        vec![Place::Channel(LOUNGE), openings],
        "gg",
        1,
        "Good game!",
    )
    .await;

    chat.say_in(CHESS, "chess", "games", "gg").await;
    chat.say_in(CHESS, "chess", "openings", "gg").await;
    chat.say_in(LOUNGE, "lounge", "anything", "gg").await;

    assert_eq!(
        chat.replies(),
        [
            (topic("chess", "openings"), "Good game!".to_owned()),
            (topic("lounge", "anything"), "Good game!".to_owned()),
        ]
    );
}

#[sqlx::test]
async fn a_response_with_a_bot_is_answered_by_that_bot(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_as("tips", "gg", 1, "Good game!").await;

    chat.say("chess", "games", "gg").await;

    assert_eq!(chat.replies(), []);
    assert_eq!(
        chat.bots.sent(),
        [(
            BotName::try_new("tips").unwrap(),
            topic("chess", "games"),
            "Good game!".to_owned()
        )]
    );
}

#[sqlx::test]
async fn a_response_bot_s_own_message_is_not_answered(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_as("tips", "gg", 1, "Good game, gg!").await;

    chat.say_from(TIPS, "chess", "games", "Good game, gg!")
        .await;

    assert_eq!(chat.bots.sent(), []);
}

#[sqlx::test]
async fn a_response_whose_bot_is_not_configured_is_left_out_and_reported_once(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_as("gone", "gg", 1, "Good game!").await;
    let gone = chat.responses.list(None).await.unwrap()[0].id;

    chat.say("chess", "games", "gg").await;
    chat.say("chess", "games", "gg").await;

    assert_eq!(
        chat.replies(),
        [(
            topic("chess", "chessters - log"),
            format!(
                "Response `{gone}` `gg` is left out: its puppet bot `gone` is not configured, or could not sign in. Add it again with a configured puppet bot, or without one."
            )
        )]
    );
}

#[sqlx::test]
async fn a_response_whose_bot_is_still_signing_in_is_left_out_without_a_report(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_as("slow", "gg", 1, "Good game!").await;
    chat.save("gg", 2, "Well played!").await;

    chat.say("chess", "games", "gg").await;

    assert_eq!(
        chat.replies(),
        [(topic("chess", "games"), "Well played!".to_owned())]
    );
}

#[sqlx::test]
async fn a_phrase_waits_out_its_cooldown_in_one_topic_but_not_in_others(pool: PgPool) {
    let chat = Chat::start(pool, Duration::from_hours(1));
    chat.save("gg", 1, "Good game!").await;

    chat.say("chess", "games", "gg").await;
    chat.say("chess", "games", "gg again").await;
    chat.say("chess", "round 2", "gg").await;

    assert_eq!(
        chat.replies(),
        [
            (topic("chess", "games"), "Good game!".to_owned()),
            (topic("chess", "round 2"), "Good game!".to_owned()),
        ]
    );
}

#[sqlx::test]
async fn an_exact_phrase_is_answered_only_in_its_own_case(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_exact("GG", 1, "GG WP!").await;

    chat.say("chess", "games", "gg").await;
    chat.say("chess", "games", "Gg").await;
    chat.say("chess", "games", "GG!").await;

    assert_eq!(
        chat.replies(),
        [(topic("chess", "games"), "GG WP!".to_owned())]
    );
}

#[sqlx::test]
async fn a_whole_message_response_answers_only_a_message_that_is_its_phrase(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_whole_message("elo", 1, "Ratings are just numbers.")
        .await;

    chat.say("chess", "games", "what is my elo?").await;
    chat.say("chess", "games", " ELO ").await;

    assert_eq!(
        chat.replies(),
        [(
            topic("chess", "games"),
            "Ratings are just numbers.".to_owned()
        )]
    );
}

#[sqlx::test]
async fn a_message_is_answered_once_from_every_response_its_case_matches(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save("gg", 1, "Good game!").await;
    chat.save_exact("GG", 2, "GG WP!").await;

    for _ in 0..20 {
        chat.say("chess", "games", "GG").await;
    }
    for _ in 0..20 {
        chat.say("chess", "games", "gg").await;
    }

    let replies = chat.replies();
    assert_eq!(replies.len(), 40);
    let (shouted, quiet) = replies.split_at(20);
    let shouted: BTreeSet<&str> = shouted.iter().map(|(_, text)| text.as_str()).collect();
    let quiet: BTreeSet<&str> = quiet.iter().map(|(_, text)| text.as_str()).collect();
    assert_eq!(shouted, BTreeSet::from(["Good game!", "GG WP!"]));
    assert_eq!(quiet, BTreeSet::from(["Good game!"]));
}

#[sqlx::test]
async fn a_phrase_in_another_case_waits_out_the_same_cooldown(pool: PgPool) {
    let chat = Chat::start(pool, Duration::from_hours(1));
    chat.save("gg", 1, "Good game!").await;
    chat.save_exact("GG", 2, "GG WP!").await;

    chat.say("chess", "games", "gg").await;
    chat.say("chess", "games", "GG").await;

    assert_eq!(
        chat.replies(),
        [(topic("chess", "games"), "Good game!".to_owned())]
    );
}

#[sqlx::test]
async fn a_when_tagged_response_answers_only_a_message_that_tags_me(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_when_tagged(None, Extent::WholeMessage, "gg", "Good game!")
        .await;

    chat.say("chess", "games", "gg").await;
    chat.say("chess", "games", "@**Tips Bot** gg").await;
    chat.say("chess", "games", "@**Arboters** gg").await;
    chat.say("chess", "games", "@_**Arboters|1** gg").await;

    assert_eq!(
        chat.replies(),
        [
            (topic("chess", "games"), "Good game!".to_owned()),
            (topic("chess", "games"), "Good game!".to_owned()),
        ]
    );
}

#[sqlx::test]
async fn a_when_tagged_puppet_response_answers_only_a_message_that_tags_its_puppet(pool: PgPool) {
    let chat = Chat::start(pool, Duration::ZERO);
    chat.save_when_tagged(Some("tips"), Extent::Anywhere, "tips", "Read the tips.")
        .await;

    chat.say("chess", "games", "@**Tips Bot**").await;
    chat.say("chess", "games", "@**Arboters** any tips?").await;
    chat.say("chess", "games", "@**Tips Bot** any tips?").await;

    assert_eq!(chat.replies(), []);
    assert_eq!(
        chat.bots.sent(),
        [(
            BotName::try_new("tips").unwrap(),
            topic("chess", "games"),
            "Read the tips.".to_owned()
        )]
    );
}
