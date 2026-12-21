use kameo::actor::Spawn;
use serde::Deserialize;
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::mpsc;

use super::*;
use crate::chat::{ChatUserId, CommandText, Conversation, FullName, MessageId, Revision, Role};

const LIFETIME: Duration = Duration::from_hours(1);
const SENDER: ChatUserId = ChatUserId(10);
const REPLY: MessageId = MessageId(5000);
const SCHEDULING: Proposer = Proposer("scheduling");

#[derive(Debug)]
struct Word(&'static str);

#[derive(Debug)]
struct Answerer {
    handling: Handling,
    heard: mpsc::UnboundedSender<&'static str>,
}

impl Actor for Answerer {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        answerer: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(answerer))
    }
}

impl Message<Word> for Answerer {
    type Reply = Handling;

    fn handle(
        &mut self,
        Word(word): Word,
        _: &mut Context<Self, Self::Reply>,
    ) -> impl Future<Output = Handling> + Send {
        self.heard.send(word).unwrap();
        std::future::ready(self.handling.clone())
    }
}

fn answers(markdown: &str) -> Handling {
    Handling::Answered(OutgoingMessage::new(markdown.to_owned()))
}

fn message(text: &str) -> IncomingMessage {
    said_by(Role::Member, text)
}

fn said_by(role: Role, text: &str) -> IncomingMessage {
    IncomingMessage {
        id: MessageId(1),
        revision: Revision::Original,
        sender: SENDER,
        sender_name: FullName::try_new("Member").unwrap(),
        role,
        reply_to: Conversation::Direct { user_id: SENDER },
        text: CommandText::new(text),
    }
}

fn listening(
    word: &'static str,
    handling: Handling,
) -> (Listener, mpsc::UnboundedReceiver<&'static str>) {
    let (heard, received) = mpsc::unbounded_channel();
    let answerer = Answerer::spawn(Answerer { handling, heard });
    let listener = Listener::new(
        move |message: &IncomingMessage| {
            message
                .text
                .split_whitespace()
                .any(|each| each == word)
                .then_some(Word(word))
        },
        answerer.reply_recipient::<Word>(),
    );
    (listener, received)
}

fn commands(listeners: Vec<Listener>, pool: &PgPool) -> Commands<PostgresConfirmations> {
    Commands::new(
        listeners,
        PostgresConfirmations::new(pool.clone()),
        LIFETIME,
    )
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Game(String);

#[derive(Debug)]
struct Pairing(String);

#[derive(Debug)]
struct Scheduler {
    confirmed: mpsc::UnboundedSender<Game>,
}

impl Actor for Scheduler {
    type Args = Self;
    type Error = Infallible;

    fn on_start(
        scheduler: Self,
        _: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        std::future::ready(Ok(scheduler))
    }
}

impl Message<Pairing> for Scheduler {
    type Reply = Handling<Game>;

    fn handle(
        &mut self,
        Pairing(pairing): Pairing,
        _: &mut Context<Self, Self::Reply>,
    ) -> impl Future<Output = Handling<Game>> + Send {
        let prompt = OutgoingMessage::new(format!("Schedule {pairing}?"));
        std::future::ready(Handling::Proposed(prompt, Game(pairing)))
    }
}

impl Message<Confirmed<Game>> for Scheduler {
    type Reply = OutgoingMessage;

    fn handle(
        &mut self,
        Confirmed(game): Confirmed<Game>,
        _: &mut Context<Self, Self::Reply>,
    ) -> impl Future<Output = OutgoingMessage> + Send {
        let answer = OutgoingMessage::new(format!("Scheduled {}.", game.0));
        self.confirmed.send(game).unwrap();
        std::future::ready(answer)
    }
}

fn scheduling() -> (Listener, mpsc::UnboundedReceiver<Game>) {
    let (confirmed, confirming) = mpsc::unbounded_channel();
    let scheduler = Scheduler::spawn(Scheduler { confirmed });
    let listener = Listener::proposing(
        |message: &IncomingMessage| {
            message
                .text
                .strip_prefix("schedule ")
                .map(|pairing| Pairing(pairing.to_owned()))
        },
        scheduler.clone().reply_recipient::<Pairing>(),
        SCHEDULING,
        scheduler.reply_recipient::<Confirmed<Game>>(),
    );
    (listener, confirming)
}

async fn proposed(
    commands: &ActorRef<Commands<PostgresConfirmations>>,
    text: &str,
) -> CommandReply {
    let reply = commands.ask(message(text)).await.unwrap();
    commands
        .ask(Replied {
            reply: REPLY,
            confirmer: reply.confirmer,
            proposals: reply.proposals.clone(),
        })
        .await
        .unwrap();
    reply
}

async fn confirmed_by_sender(
    commands: &ActorRef<Commands<PostgresConfirmations>>,
) -> Option<OutgoingMessage> {
    commands
        .ask(Confirm {
            reply: REPLY,
            confirmer: SENDER,
        })
        .await
        .unwrap()
}

#[sqlx::test]
async fn only_listeners_whose_parser_matches_are_asked(pool: PgPool) {
    let (help, mut help_heard) = listening("help", answers("help"));
    let (tell, mut tell_heard) = listening("tell", answers("tell"));
    let commands = Commands::spawn(commands(vec![help, tell], &pool));

    let reply = commands.ask(message("tell me")).await.unwrap();

    assert_eq!(reply.markdown(), "tell");
    assert_eq!(tell_heard.recv().await, Some("tell"));
    assert!(help_heard.try_recv().is_err());
}

#[sqlx::test]
async fn answers_are_joined_in_the_order_of_the_listeners(pool: PgPool) {
    let (subscriptions, _subscriptions_heard) = listening("help", answers("subscriptions"));
    let (responses, _responses_heard) = listening("help", answers("responses"));
    let commands = Commands::spawn(commands(vec![subscriptions, responses], &pool));

    let reply = commands.ask(message("help")).await.unwrap();

    assert_eq!(reply.markdown(), "subscriptions\n\nresponses");
}

#[sqlx::test]
async fn a_message_no_parser_matches_is_unrecognized(pool: PgPool) {
    let (help, _help_heard) = listening("help", answers("help"));
    let commands = Commands::spawn(commands(vec![help], &pool));

    let reply = commands.ask(message("hello")).await.unwrap();

    assert_eq!(reply.markdown(), UNRECOGNIZED);
}

#[sqlx::test]
async fn a_message_every_match_declines_is_unrecognized(pool: PgPool) {
    let (help, mut help_heard) = listening("help", Handling::Declined);
    let commands = Commands::spawn(commands(vec![help], &pool));

    let reply = commands.ask(message("help")).await.unwrap();

    assert_eq!(reply.markdown(), UNRECOGNIZED);
    assert_eq!(help_heard.recv().await, Some("help"));
}

const TELL: Entry = Entry {
    section: Section::Everyone,
    command: "tell",
    summary: "hear about games",
};
const LINK: Entry = Entry {
    section: Section::Everyone,
    command: "link",
    summary: "link accounts",
};
const REGISTER: Entry = Entry {
    section: Section::Moderators,
    command: "register",
    summary: "register channels",
};

#[sqlx::test]
async fn contents_list_everyones_commands_before_the_moderators_in_the_order_of_the_listeners(
    pool: PgPool,
) {
    let (tell, _tell_heard) = listening("help", Handling::Contents(&[TELL]));
    let (register, _register_heard) = listening("help", Handling::Contents(&[REGISTER, LINK]));
    let commands = Commands::spawn(commands(vec![tell, register], &pool));

    let reply = commands
        .ask(said_by(Role::Moderator, "help"))
        .await
        .unwrap();

    assert_eq!(
        reply.markdown(),
        "**Commands**\n- `tell`: hear about games\n- `link`: link accounts\n\n**Moderator commands**\n- `register`: register channels\n\nSend `help <command>` for details."
    );
}

#[sqlx::test]
async fn a_member_is_shown_no_moderator_commands(pool: PgPool) {
    let (tell, _tell_heard) = listening("help", Handling::Contents(&[TELL, REGISTER]));
    let commands = Commands::spawn(commands(vec![tell], &pool));

    let reply = commands.ask(message("help")).await.unwrap();

    assert_eq!(
        reply.markdown(),
        "**Commands**\n- `tell`: hear about games\n\nSend `help <command>` for details."
    );
}

#[sqlx::test]
async fn a_page_is_answered_instead_of_the_contents(pool: PgPool) {
    let (tell, _tell_heard) = listening("help", Handling::Contents(&[TELL]));
    let (schedule, _schedule_heard) = listening("help", answers("schedule page"));
    let commands = Commands::spawn(commands(vec![tell, schedule], &pool));

    let reply = commands.ask(message("help schedule")).await.unwrap();

    assert_eq!(reply.markdown(), "schedule page");
}

const PAGES: [(&str, &str); 2] = [("schedule", "schedule"), ("reschedule", "schedule")];

#[test]
fn help_alone_asks_for_the_contents() {
    for text in ["help", "Help", " help "] {
        assert_eq!(asked_for_help(text, PAGES), Some(Help::Contents), "{text}");
    }
}

#[test]
fn help_with_a_command_asks_for_its_page_even_with_a_small_typo() {
    for text in [
        "help schedule",
        "help Reschedule",
        "help shedule",
        "help schedule me",
    ] {
        assert_eq!(
            asked_for_help(text, PAGES),
            Some(Help::Page("schedule")),
            "{text}"
        );
    }
}

#[test]
fn help_with_an_unknown_command_asks_for_the_contents() {
    assert_eq!(asked_for_help("help tell", PAGES), Some(Help::Contents));
}

#[test]
fn other_messages_are_not_asking_for_help() {
    for text in ["", "schedule", "helper", "tell me help"] {
        assert_eq!(asked_for_help(text, PAGES), None, "{text}");
    }
}

#[sqlx::test]
async fn a_proposal_is_answered_with_its_prompt_and_confirmed_by_the_domain_that_proposed_it(
    pool: PgPool,
) {
    let (tell, _tell_heard) = listening("tell", answers("tell"));
    let (schedule, mut confirmed) = scheduling();
    let commands = Commands::spawn(commands(vec![tell, schedule], &pool));

    let reply = proposed(&commands, "schedule alice-bob").await;
    let answer = confirmed_by_sender(&commands).await;

    assert_eq!(reply.markdown(), "Schedule alice-bob?");
    assert_eq!(reply.confirmer, SENDER);
    assert_eq!(
        answer,
        Some(OutgoingMessage::new("Scheduled alice-bob.".to_owned()))
    );
    assert_eq!(confirmed.recv().await, Some(Game("alice-bob".to_owned())));
}

#[sqlx::test]
async fn a_proposal_is_confirmed_after_a_restart(pool: PgPool) {
    let (schedule, _confirmed) = scheduling();
    let before = Commands::spawn(commands(vec![schedule], &pool));
    proposed(&before, "schedule alice-bob").await;
    before.stop_gracefully().await.unwrap();
    before.wait_for_shutdown().await;
    let (schedule, mut confirmed) = scheduling();
    let after = Commands::spawn(commands(vec![schedule], &pool));

    let answer = confirmed_by_sender(&after).await;

    assert_eq!(
        answer,
        Some(OutgoingMessage::new("Scheduled alice-bob.".to_owned()))
    );
    assert_eq!(confirmed.recv().await, Some(Game("alice-bob".to_owned())));
}

#[sqlx::test]
async fn a_reply_that_no_longer_proposes_withdraws_what_it_proposed(pool: PgPool) {
    let (schedule, mut confirmed) = scheduling();
    let commands = Commands::spawn(commands(vec![schedule], &pool));
    proposed(&commands, "schedule alice-bob").await;

    commands
        .ask(Replied {
            reply: REPLY,
            confirmer: SENDER,
            proposals: Vec::new(),
        })
        .await
        .unwrap();

    assert_eq!(confirmed_by_sender(&commands).await, None);
    assert!(confirmed.try_recv().is_err());
}

#[sqlx::test]
async fn a_proposal_no_listener_proposes_any_more_confirms_nothing(pool: PgPool) {
    let (schedule, mut confirmed) = scheduling();
    let commands = Commands::spawn(commands(vec![schedule], &pool));
    commands
        .ask(Replied {
            reply: REPLY,
            confirmer: SENDER,
            proposals: vec![Proposal::new(Proposer("retired"), json!("alice-bob"))],
        })
        .await
        .unwrap();

    assert_eq!(confirmed_by_sender(&commands).await, None);
    assert!(confirmed.try_recv().is_err());
}
