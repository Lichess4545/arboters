use std::collections::BTreeMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use kameo::actor::Spawn;
use serde_json::{Value, json};
use sqlx::PgPool;
use tokio::sync::mpsc;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::accounts::{PostgresAccounts, Rule, Sharing, Slot};
use crate::chat::{
    ChannelId, ChannelName, CommandText, DeliveryError, FullName, MessageId, MessageText, Revision,
    Role,
};
use crate::commands::UNRECOGNIZED;
use crate::heltour::{Heltour, league};
use crate::league_channels::{NewRegistration, Place, PostgresLeagueChannels};
use crate::lichess::{Clock, Variant};
use crate::testing::{
    Collector, StartedCommands, commands, heltour_at, link, named_league, set_rule, tag, user_id,
};

const PLAYER: ChatUserId = ChatUserId(10);
const SCHEDULED: &str = r#"{"updated": 1, "reversed": false, "white": "alice", "black": "bob", "game_link_changed": false, "result_changed": false}"#;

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

#[derive(Debug)]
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

    async fn handle(&mut self, _: Overhear, _: &mut Context<Self, Self::Reply>) {}
}

fn league(tag_name: &str, name: &str, minutes: u32) -> League {
    League {
        tag: tag(tag_name),
        name: league::Name::try_new(name).unwrap(),
        time_control: Some(Clock {
            initial_seconds: minutes * 60,
            increment_seconds: minutes,
        }),
        variant: Variant::Standard,
        rated: true,
    }
}

fn milliseconds(at: OffsetDateTime) -> i64 {
    i64::try_from(at.unix_timestamp_nanos() / 1_000_000).unwrap()
}

fn pairing(white: &str, black: &str) -> Value {
    let side = |id: &str| json!({"user": {"id": id}});
    json!({"players": {"white": side(white), "black": side(black)}})
}

struct Round {
    starts: OffsetDateTime,
    ends: OffsetDateTime,
}

impl Round {
    fn current() -> Self {
        let now = OffsetDateTime::now_utc();
        Self {
            starts: now - time::Duration::days(2),
            ends: now + time::Duration::days(5),
        }
    }

    fn tomorrow(&self) -> String {
        (self.starts + time::Duration::days(3)).date().to_string()
    }

    fn in_ten_days(&self) -> String {
        (self.ends + time::Duration::days(5)).date().to_string()
    }
}

struct Chat {
    scheduler:
        ActorRef<Scheduler<PostgresLeagueChannels, Heltour, PostgresAccounts, RecordingMessenger>>,
    pool: PgPool,
    commands: StartedCommands,
    channels: PostgresLeagueChannels,
    messenger: RecordingMessenger,
    heltour: MockServer,
    round: Round,
    announced: mpsc::UnboundedReceiver<GameScheduled>,
}

impl Chat {
    async fn start(pool: PgPool, pairings: &[(&str, &[(&str, &str)])]) -> Self {
        let round = Round::current();
        let heltour = MockServer::start().await;
        for (id, (league, games)) in (1_u32..).zip(pairings) {
            Mock::given(method("GET"))
                .and(path(format!("/api/v2/leagues/{league}/rounds/")))
                .and(query_param("active", "true"))
                .respond_with(ResponseTemplate::new(200).set_body_json(json!({"rounds": [
                    {"id": id, "startsAt": milliseconds(round.starts), "endsAt": milliseconds(round.ends)}
                ]})))
                .mount(&heltour)
                .await;
            let games: Vec<Value> = games
                .iter()
                .map(|(white, black)| pairing(white, black))
                .collect();
            Mock::given(method("GET"))
                .and(path(format!("/api/v2/leagues/{league}/rounds/{id}/")))
                .respond_with(
                    ResponseTemplate::new(200).set_body_json(json!({ "pairings": games })),
                )
                .mount(&heltour)
                .await;
        }
        let (_, active_leagues) = watch::channel(ActiveLeagues {
            leagues: vec![
                league("lonewolf", "Lone Wolf", 30),
                league("team4545", "Team 4545 League", 45),
            ],
        });
        let channels = PostgresLeagueChannels::new(pool.clone());
        let messenger = RecordingMessenger::default();
        let inbox = FakeInbox::spawn(FakeInbox);
        let (announcements, announced) = mpsc::unbounded_channel();
        let scheduler = Scheduler::spawn((
            Scheduler::new(
                channels.clone(),
                heltour_at(&heltour),
                PostgresAccounts::new(pool.clone()),
                messenger.clone(),
                active_leagues,
                Collector::spawn(Collector(announcements)).recipient(),
            ),
            inbox.recipient(),
        ));
        scheduler.wait_for_startup().await;
        let commands = commands(vec![Scheduler::listener(scheduler.clone())], pool.clone());
        Self {
            scheduler,
            pool,
            commands,
            channels,
            messenger,
            heltour,
            round,
            announced,
        }
    }

    async fn next_announcement(&mut self) -> GameScheduled {
        self.announced.recv().await.unwrap()
    }

    fn announced_nothing(&mut self) -> bool {
        self.announced.try_recv().is_err()
    }

    async fn heltour_answers(&self, body: &str) {
        Mock::given(method("POST"))
            .and(path("/api/update_pairing/"))
            .respond_with(ResponseTemplate::new(200).set_body_string(body))
            .mount(&self.heltour)
            .await;
    }

    async fn register(&self, league: &str, place: Place) {
        self.channels
            .register(NewRegistration {
                league: tag(league).monitored(),
                intent: Intent::Scheduling,
                place,
                registered_by: ChatUserId(11),
            })
            .await
            .unwrap();
    }

    async fn reply(&self, reply_to: Conversation, text: &str) -> String {
        self.reply_as(Role::Member, reply_to, text).await
    }

    async fn reply_as(&self, role: Role, reply_to: Conversation, text: &str) -> String {
        self.commands
            .ask(IncomingMessage {
                id: MessageId(1),
                revision: Revision::Original,
                sender: PLAYER,
                sender_name: FullName::try_new("Player").unwrap(),
                role,
                reply_to,
                text: CommandText::new(text),
            })
            .await
            .unwrap()
            .markdown()
            .to_owned()
    }

    async fn direct(&self, text: &str) -> String {
        self.reply(Conversation::Direct { user_id: PLAYER }, text)
            .await
    }

    async fn overhear(&self, channel: &str, topic: &str, text: &str) {
        self.scheduler
            .ask(OverheardMessage {
                sender: PLAYER,
                channel_id: ChannelId(1),
                channel: ChannelName::try_new(channel).unwrap(),
                topic: TopicName::try_new(topic).unwrap(),
                text: MessageText::new(text.to_owned()),
            })
            .await
            .unwrap();
    }

    async fn link_shared(&self, account: &str) {
        link(&self.pool, PLAYER, &Slot::Shared, account, &[]).await;
    }

    fn delivered(&self) -> Vec<(Conversation, String)> {
        self.messenger.deliveries.lock().unwrap().clone()
    }

    async fn schedules_sent(&self) -> Vec<BTreeMap<String, String>> {
        self.heltour
            .received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|request| request.method.as_str() == "POST")
            .map(|request| {
                url::form_urlencoded::parse(&request.body)
                    .into_owned()
                    .collect()
            })
            .collect()
    }
}

fn topic(channel: &str, topic: &str) -> Conversation {
    Conversation::Topic {
        channel: ChannelName::try_new(channel).unwrap(),
        topic: TopicName::try_new(topic).unwrap(),
    }
}

fn whole(channel: &str) -> Place {
    Place::Channel(ChannelName::try_new(channel).unwrap())
}

fn scheduled_reply(white: &str, black: &str, league: &str, date: &str, text: &str) -> String {
    format!(
        "{white} (_white pieces_) vs {black} (_black pieces_) in **{league}** is scheduled for <time:{date}T18:00:00+00:00>. The time was parsed from:\n> {text}"
    )
}

const LONEWOLF: &[(&str, &str)] = &[("alice", "bob"), ("carol", "dave")];

#[sqlx::test]
async fn a_direct_message_naming_the_league_schedules_the_pairing_in_heltour(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(SCHEDULED).await;
    let date = chat.round.tomorrow();
    let text = format!("schedule @Alice v bob {date} 18:00 in lonewolf");

    assert_eq!(
        chat.direct(&text).await,
        scheduled_reply("alice", "bob", "Lone Wolf", &date, &text)
    );
    assert_eq!(
        chat.schedules_sent().await,
        [BTreeMap::from([
            ("league".to_owned(), "lonewolf".to_owned()),
            ("white".to_owned(), "alice".to_owned()),
            ("black".to_owned(), "bob".to_owned()),
            ("datetime".to_owned(), format!("{date}T18:00:00+00:00")),
        ])]
    );
}

#[sqlx::test]
async fn colors_heltour_reversed_are_shown_and_announced_as_heltour_has_them(pool: PgPool) {
    let mut chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(r#"{"updated": 1, "reversed": true, "white": "bob", "black": "alice"}"#)
        .await;
    let date = chat.round.tomorrow();
    let text = format!("reschedule alice v bob {date} 18:00 in Lone Wolf");

    assert_eq!(
        chat.direct(&text).await,
        scheduled_reply("bob", "alice", "Lone Wolf", &date, &text)
    );
    let announced = chat.next_announcement().await;
    assert_eq!(announced.league, tag("lonewolf").monitored());
    assert_eq!(
        announced.pairing,
        Pairing {
            white: user_id("bob"),
            black: user_id("alice"),
        }
    );
    assert_eq!(announced.at.date().to_string(), date);
}

#[sqlx::test]
async fn a_message_overheard_in_a_registered_channel_is_scheduled_and_answered_there(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(SCHEDULED).await;
    chat.register("lonewolf", whole("lonewolf")).await;
    let date = chat.round.tomorrow();
    let text = format!("alice vs bob {date} 18:00 GMT");

    chat.overhear("lonewolf", "round 7", &text).await;

    assert_eq!(
        chat.delivered(),
        [(
            topic("lonewolf", "round 7"),
            scheduled_reply("alice", "bob", "Lone Wolf", &date, &text)
        )]
    );
}

#[sqlx::test]
async fn a_registered_topic_overrides_its_channel(pool: PgPool) {
    let chat = Chat::start(
        pool,
        &[("lonewolf", LONEWOLF), ("team4545", &[("alice", "bob")])],
    )
    .await;
    chat.heltour_answers(SCHEDULED).await;
    chat.register("team4545", whole("scheduling")).await;
    chat.register(
        "lonewolf",
        Place::Topic {
            channel: ChannelName::try_new("scheduling").unwrap(),
            topic: TopicName::try_new("lone wolf").unwrap(),
        },
    )
    .await;

    chat.overhear(
        "scheduling",
        "lone wolf",
        &format!("alice v bob {} 18:00", chat.round.tomorrow()),
    )
    .await;

    let sent = chat.schedules_sent().await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["league"], "lonewolf");
}

#[sqlx::test]
async fn messages_overheard_elsewhere_or_without_a_schedule_get_no_answer(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(SCHEDULED).await;
    chat.register("lonewolf", whole("lonewolf")).await;
    let date = chat.round.tomorrow();

    chat.overhear("general", "chat", &format!("alice v bob {date} 18:00"))
        .await;
    chat.overhear("lonewolf", "round 7", "good luck alice and bob")
        .await;
    chat.overhear(
        "lonewolf",
        "round 7",
        "alice v bob, maybe around 6 tomorrow?",
    )
    .await;
    chat.overhear("lonewolf", "round 7", &format!("alice v erin {date} 18:00"))
        .await;

    assert_eq!(chat.delivered(), []);
    assert_eq!(chat.schedules_sent().await, Vec::<BTreeMap<_, _>>::new());
}

#[sqlx::test]
async fn an_overheard_schedule_of_players_who_are_not_paired_is_answered(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.register("lonewolf", whole("lonewolf")).await;

    chat.overhear(
        "lonewolf",
        "round 7",
        &format!("alice v carol {} 18:00", chat.round.tomorrow()),
    )
    .await;

    assert_eq!(
        chat.delivered(),
        [(
            topic("lonewolf", "round 7"),
            "I couldn't find your pairing in **Lone Wolf**. Name both players by their Lichess usernames, like `<white> v <black> wed 18:00`.".to_owned()
        )]
    );
}

#[sqlx::test]
async fn a_time_outside_the_round_is_answered_and_not_sent_to_heltour(pool: PgPool) {
    let mut chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    let date = chat.round.in_ten_days();
    let text = format!("schedule alice v bob {date} 18:00 in lonewolf");

    let reply = chat.direct(&text).await;

    assert!(
        reply.starts_with("alice vs bob in **Lone Wolf** is to be played between <time:"),
        "{reply}"
    );
    assert!(
        reply.contains(&format!(
            "and <time:{date}T18:00:00+00:00> is outside the round, so I did not schedule it."
        )),
        "{reply}"
    );
    assert_eq!(chat.schedules_sent().await, Vec::<BTreeMap<_, _>>::new());
    assert!(chat.announced_nothing());
}

#[sqlx::test]
async fn heltours_refusals_are_explained(pool: PgPool) {
    for (error, reply) in [
        (
            "not_found",
            "I couldn't find your pairing in **Lone Wolf**. Name both players by their Lichess usernames, like `schedule <white> v <black> wed 18:00`.",
        ),
        (
            "no_matching_rounds",
            "There is currently no active round in **Lone Wolf**. If this is a mistake, contact a moderator.",
        ),
        (
            "ambiguous",
            "The pairing you are trying to schedule is ambiguous. Please contact a moderator.",
        ),
    ] {
        let chat = Chat::start(pool.clone(), &[("lonewolf", LONEWOLF)]).await;
        chat.heltour_answers(&format!(r#"{{"updated": 0, "error": "{error}"}}"#))
            .await;

        assert_eq!(
            chat.direct(&format!(
                "schedule alice v bob {} 18:00 in lonewolf",
                chat.round.tomorrow()
            ))
            .await,
            reply,
            "{error}"
        );
    }
}

#[sqlx::test]
async fn a_direct_message_without_a_league_is_asked_for_one(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;

    assert_eq!(
        chat.direct("schedule alice v bob wed 18:00").await,
        "I can't tell which league this is for. The active leagues are `lonewolf`, `team4545`. Try `schedule alice v bob wed 18:00 in lonewolf` or `schedule alice v bob wed 18:00 in team4545`."
    );
}

#[sqlx::test]
async fn a_mention_in_a_channel_named_for_a_league_schedules_in_that_league(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(SCHEDULED).await;
    let date = chat.round.tomorrow();
    let text = format!("schedule alice v bob {date} 18:00");

    assert_eq!(
        chat.reply(topic("lonewolf-scheduling", "round 7"), &text)
            .await,
        scheduled_reply("alice", "bob", "Lone Wolf", &date, &text)
    );
}

#[sqlx::test]
async fn a_pairing_in_two_registered_leagues_asks_which_one(pool: PgPool) {
    let chat = Chat::start(
        pool,
        &[("lonewolf", LONEWOLF), ("team4545", &[("bob", "alice")])],
    )
    .await;
    chat.register("lonewolf", whole("scheduling")).await;
    chat.register("team4545", whole("scheduling")).await;

    assert_eq!(
        chat.reply(
            topic("scheduling", "general"),
            "schedule alice v bob wed 18:00"
        )
        .await,
        "Those players are paired in more than one league. Try `schedule alice v bob wed 18:00 in lonewolf` or `schedule alice v bob wed 18:00 in team4545`."
    );
}

#[sqlx::test]
async fn a_found_pairing_without_a_readable_time_is_answered(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;

    let reply = chat
        .direct("schedule alice v bob sometime soon in lonewolf")
        .await;

    assert!(
        reply.starts_with(
            "I found alice vs bob in **Lone Wolf**, but I couldn't read a date and time."
        ),
        "{reply}"
    );
}

#[sqlx::test]
async fn a_mention_naming_no_pairing_is_answered(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;

    assert_eq!(
        chat.direct("schedule erin v frank wed 18:00 in lonewolf")
            .await,
        "I couldn't find your pairing in **Lone Wolf**. Name both players by their Lichess usernames, like `schedule <white> v <black> wed 18:00`."
    );
}

#[sqlx::test]
async fn help_is_answered_and_other_commands_are_unrecognized(pool: PgPool) {
    let chat = Chat::start(pool, &[]).await;

    assert!(chat.direct("help").await.contains("- `schedule`: "));
    for text in ["help schedule", "help reschedule", "help shedule"] {
        assert!(
            chat.direct(text).await.starts_with("**Scheduling**"),
            "{text}"
        );
    }
    assert_eq!(
        chat.direct("tell me when a game starts in lonewolf").await,
        UNRECOGNIZED
    );
}

#[sqlx::test]
async fn the_help_page_tells_members_that_moderators_register_channels(pool: PgPool) {
    let chat = Chat::start(pool, &[]).await;

    let page = chat.direct("help schedule").await;

    assert!(
        page.ends_with(
            "Moderators register channels and topics for a league's scheduling. Ask one to register yours."
        ),
        "{page}"
    );
}

#[sqlx::test]
async fn the_help_page_shows_moderators_how_to_register_channels(pool: PgPool) {
    let chat = Chat::start(pool, &[]).await;

    let page = chat
        .reply_as(
            Role::Moderator,
            Conversation::Direct { user_id: PLAYER },
            "help schedule",
        )
        .await;

    assert!(
        page.ends_with(
            "Register a channel with `register this channel for scheduling in <league>`, or one topic with `register this topic for scheduling in <league>`. See `help register`."
        ),
        "{page}"
    );
}

#[sqlx::test]
async fn a_time_alone_in_a_registered_channel_schedules_the_pairing_of_the_senders_account(
    pool: PgPool,
) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(SCHEDULED).await;
    chat.register("lonewolf", whole("lonewolf")).await;
    chat.link_shared("bob").await;
    let date = chat.round.tomorrow();
    let text = format!("{date} 18:00");

    chat.overhear("lonewolf", "round 7", &text).await;

    assert_eq!(
        chat.delivered(),
        [(
            topic("lonewolf", "round 7"),
            scheduled_reply("alice", "bob", "Lone Wolf", &date, &text)
        )]
    );
    let sent = chat.schedules_sent().await;
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0]["white"].as_str(), sent[0]["black"].as_str()),
        ("alice", "bob")
    );
}

#[sqlx::test]
async fn a_zulip_global_time_alone_in_a_registered_channel_schedules_the_pairing_of_the_senders_account(
    pool: PgPool,
) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(SCHEDULED).await;
    chat.register("lonewolf", whole("lonewolf")).await;
    chat.link_shared("bob").await;
    let date = chat.round.tomorrow();
    let text = format!("<time:{date}T19:00:00+01:00>");

    chat.overhear("lonewolf", "round 7", &text).await;

    assert_eq!(
        chat.delivered(),
        [(
            topic("lonewolf", "round 7"),
            scheduled_reply("alice", "bob", "Lone Wolf", &date, &text)
        )]
    );
    assert_eq!(chat.schedules_sent().await.len(), 1);
}

#[sqlx::test]
async fn a_time_alone_naming_a_league_schedules_the_pairing_of_the_senders_account(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(SCHEDULED).await;
    chat.link_shared("alice").await;
    let date = chat.round.tomorrow();
    let text = format!("schedule {date} 18:00 in lonewolf");

    assert_eq!(
        chat.direct(&text).await,
        scheduled_reply("alice", "bob", "Lone Wolf", &date, &text)
    );
}

#[sqlx::test]
async fn a_time_alone_in_a_league_with_separate_accounts_uses_the_account_linked_for_it(
    pool: PgPool,
) {
    let chat = Chat::start(
        pool,
        &[("lonewolf", LONEWOLF), ("team4545", &[("carol", "dave")])],
    )
    .await;
    chat.heltour_answers(SCHEDULED).await;
    let team4545 = tag("team4545").monitored();
    set_rule(&chat.pool, &team4545, Rule::Accounts(Sharing::Separate)).await;
    chat.link_shared("alice").await;
    link(
        &chat.pool,
        PLAYER,
        &Slot::Separate(team4545),
        "carol",
        &[named_league("heltour", "team4545", "Team 4545 League")],
    )
    .await;
    chat.register("team4545", whole("team4545")).await;

    chat.overhear(
        "team4545",
        "round 2",
        &format!("{} 18:00", chat.round.tomorrow()),
    )
    .await;

    let sent = chat.schedules_sent().await;
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (
            sent[0]["league"].as_str(),
            sent[0]["white"].as_str(),
            sent[0]["black"].as_str()
        ),
        ("team4545", "carol", "dave")
    );
}

#[sqlx::test]
async fn a_time_alone_from_a_sender_without_a_linked_account_points_to_link(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.register("lonewolf", whole("lonewolf")).await;

    chat.overhear(
        "lonewolf",
        "round 7",
        &format!("{} 18:00", chat.round.tomorrow()),
    )
    .await;

    assert_eq!(
        chat.delivered(),
        [(
            topic("lonewolf", "round 7"),
            "I don't know which Lichess account you play **Lone Wolf** with, so I can't find your pairing. Send me `link` in a direct message to link your account, or name both players, like `<white> v <black> wed 18:00`.".to_owned()
        )]
    );
    assert_eq!(chat.schedules_sent().await, Vec::<BTreeMap<_, _>>::new());
}

#[sqlx::test]
async fn a_time_alone_from_a_sender_without_a_pairing_is_answered(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.register("lonewolf", whole("lonewolf")).await;
    chat.link_shared("erin").await;

    chat.overhear(
        "lonewolf",
        "round 7",
        &format!("{} 18:00", chat.round.tomorrow()),
    )
    .await;

    assert_eq!(
        chat.delivered(),
        [(
            topic("lonewolf", "round 7"),
            "erin, the Lichess account you play **Lone Wolf** with, has no pairing in the current round.".to_owned()
        )]
    );
}

#[sqlx::test]
async fn a_time_alone_where_two_leagues_are_registered_asks_which_one(pool: PgPool) {
    let chat = Chat::start(
        pool,
        &[("lonewolf", LONEWOLF), ("team4545", &[("bob", "alice")])],
    )
    .await;
    chat.register("lonewolf", whole("scheduling")).await;
    chat.register("team4545", whole("scheduling")).await;
    chat.link_shared("alice").await;

    chat.overhear("scheduling", "general", "wed 18:00").await;

    assert_eq!(
        chat.delivered(),
        [(
            topic("scheduling", "general"),
            "I can't tell whether this is for **Lone Wolf** or **Team 4545 League**. Try `wed 18:00 in lonewolf` or `wed 18:00 in team4545`.".to_owned()
        )]
    );
}

#[sqlx::test]
async fn schedule_scheduled_and_reschedule_wording_all_set_the_time(pool: PgPool) {
    let chat = Chat::start(pool, &[("lonewolf", LONEWOLF)]).await;
    chat.heltour_answers(SCHEDULED).await;
    chat.register("lonewolf", whole("lonewolf")).await;
    let date = chat.round.tomorrow();

    for text in [
        format!("alice v bob scheduled for {date} 18:00"),
        format!("reschedule alice v bob to {date} 18:00"),
        format!("alice v bob schedule: {date} 18:00"),
    ] {
        chat.overhear("lonewolf", "round 7", &text).await;
    }

    let sent = chat.schedules_sent().await;
    assert_eq!(sent.len(), 3);
    assert!(
        sent.iter()
            .all(|sent| sent["datetime"] == format!("{date}T18:00:00+00:00")),
        "{sent:?}"
    );
}

#[sqlx::test]
async fn the_help_page_shows_how_to_schedule_your_own_game_with_a_time_alone(pool: PgPool) {
    let chat = Chat::start(pool, &[]).await;

    let page = chat.direct("help schedule").await;

    assert!(
        page.contains("- `schedule <date> <time> in <league>` schedules your own game"),
        "{page}"
    );
    assert!(
        page.contains("Scheduling a game again moves it to the new time"),
        "{page}"
    );
}
