use std::sync::{Arc, Mutex};

use kameo::actor::Spawn;
use sqlx::PgPool;

use super::*;
use crate::chat::{ChannelName, ChatUserId, DeliveryError, MessageId};
use crate::responses::PostgresResponses;
use crate::responses::model::{NewResponse, Place, ResponseId, Source};
use crate::responses::phrase::{Extent, Matching, Phrase};
use crate::responses::tag::Tagging;
use crate::responses::testing::KnownChat;
use crate::testing::Collected;

const SITE: &str = "https://chess.zulipchat.example.com";
const MODERATOR: ChatUserId = ChatUserId(11);
const ANSWERS: ChannelId = ChannelId(7);
const ARCHIVE: ChannelId = ChannelId(8);

#[derive(Clone, Debug, Default)]
struct RecordingMessenger {
    deliveries: Arc<Mutex<Vec<(Conversation, String)>>>,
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
            .push((conversation.clone(), message.markdown().to_owned()));
        std::future::ready(Ok(()))
    }
}

struct Chat {
    follower: ActorRef<TopicFollower<PostgresResponses, RecordingMessenger, KnownChat>>,
    responses: PostgresResponses,
    messenger: RecordingMessenger,
    _inbox: Collected<WatchTopicMoves>,
}

fn place(channel: ChannelId, name: &str) -> ChannelTopic {
    ChannelTopic {
        channel,
        name: TopicName::try_new(name).unwrap(),
    }
}

impl Chat {
    fn start(pool: PgPool) -> Self {
        let responses = PostgresResponses::new(pool);
        let messenger = RecordingMessenger::default();
        let known = KnownChat::default();
        known.channel("answers", ANSWERS);
        known.channel("archive", ARCHIVE);
        let inbox = Collected::start();
        let follower = TopicFollower::spawn((
            TopicFollower::new(
                responses.clone(),
                messenger.clone(),
                known,
                Url::parse(SITE).unwrap(),
                &Config::default(),
            ),
            inbox.recipient(),
        ));
        Self {
            follower,
            responses,
            messenger,
            _inbox: inbox,
        }
    }

    async fn save(&self, phrase: &str, topic: ChannelTopic) -> ResponseId {
        self.responses
            .add(NewResponse {
                phrase: Phrase::try_new(phrase).unwrap(),
                matching: Matching::AnyCase,
                extent: Extent::Anywhere,
                tagging: Tagging::Optional,
                source: Source::Topic(topic),
                bot: None,
                places: Vec::new(),
                added_by: MODERATOR,
            })
            .await
            .unwrap()
    }

    async fn save_kept_to(&self, phrase: &str, topic: ChannelTopic) -> ResponseId {
        self.responses
            .add(NewResponse {
                phrase: Phrase::try_new(phrase).unwrap(),
                matching: Matching::AnyCase,
                extent: Extent::Anywhere,
                tagging: Tagging::Optional,
                source: Source::Message(MessageId(1)),
                bot: None,
                places: vec![Place::Topic(topic)],
                added_by: MODERATOR,
            })
            .await
            .unwrap()
    }

    async fn moved(&self, from: ChannelTopic, to: ChannelTopic) {
        self.follower.ask(TopicMoved { from, to }).await.unwrap();
    }

    fn logged(&self) -> Vec<(Conversation, String)> {
        self.messenger.deliveries.lock().unwrap().clone()
    }
}

#[sqlx::test]
async fn responses_follow_their_topic_and_say_so_in_the_log_topic_of_its_new_channel(pool: PgPool) {
    let chat = Chat::start(pool);
    let rules = chat.save("rules", place(ANSWERS, "rules")).await;
    let help = chat.save("help", place(ANSWERS, "rules")).await;
    let gg = chat.save("gg", place(ANSWERS, "rules")).await;
    let kept = chat.save("GG", place(ARCHIVE, "old rules")).await;
    chat.save("gg", place(ANSWERS, "games")).await;
    let tips = chat.save_kept_to("tips", place(ANSWERS, "Rules")).await;

    chat.moved(place(ANSWERS, "RULES"), place(ARCHIVE, "old rules"))
        .await;

    assert_eq!(
        chat.logged(),
        [(
            Conversation::Topic {
                channel: ChannelName::try_new("archive").unwrap(),
                topic: TopicName::try_new("chessters - log").unwrap(),
            },
            format!(
                "The topic {SITE}/#narrow/channel/7/topic/RULES moved to {SITE}/#narrow/channel/8/topic/old.20rules:\n- `{help}` `help` moved with it.\n- `{rules}` `rules` moved with it.\n- `{tips}` `tips` moved with it.\n- `{gg}` was dropped, because response `{kept}` already answers its phrase there."
            )
        )]
    );
}

#[sqlx::test]
async fn a_move_of_a_topic_without_responses_is_not_logged(pool: PgPool) {
    let chat = Chat::start(pool);
    chat.save("rules", place(ANSWERS, "rules")).await;

    chat.moved(place(ANSWERS, "chatter"), place(ARCHIVE, "chatter"))
        .await;

    assert_eq!(chat.logged(), []);
}
