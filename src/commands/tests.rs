use kameo::actor::Spawn;
use tokio::sync::mpsc;

use super::*;
use crate::chat::{ChatUserId, CommandText, Conversation, FullName, MessageId, Revision, Role};

#[derive(Debug)]
struct Word(&'static str);

#[derive(Debug)]
struct Answerer {
    handling: fn() -> Handling,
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
        std::future::ready((self.handling)())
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
        sender: ChatUserId(10),
        sender_name: FullName::try_new("Member").unwrap(),
        role,
        reply_to: Conversation::Direct {
            user_id: ChatUserId(10),
        },
        text: CommandText::new(text),
    }
}

fn listening(
    word: &'static str,
    handling: fn() -> Handling,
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

#[tokio::test]
async fn only_listeners_whose_parser_matches_are_asked() {
    let (help, mut help_heard) = listening("help", || answers("help"));
    let (tell, mut tell_heard) = listening("tell", || answers("tell"));
    let commands = Commands::spawn(Commands::new(vec![help, tell]));

    let reply = commands.ask(message("tell me")).await.unwrap();

    assert_eq!(reply.markdown(), "tell");
    assert_eq!(tell_heard.recv().await, Some("tell"));
    assert!(help_heard.try_recv().is_err());
}

#[tokio::test]
async fn answers_are_joined_in_the_order_of_the_listeners() {
    let (subscriptions, _subscriptions_heard) = listening("help", || answers("subscriptions"));
    let (responses, _responses_heard) = listening("help", || answers("responses"));
    let commands = Commands::spawn(Commands::new(vec![subscriptions, responses]));

    let reply = commands.ask(message("help")).await.unwrap();

    assert_eq!(reply.markdown(), "subscriptions\n\nresponses");
}

#[tokio::test]
async fn a_message_no_parser_matches_is_unrecognized() {
    let (help, _help_heard) = listening("help", || answers("help"));
    let commands = Commands::spawn(Commands::new(vec![help]));

    let reply = commands.ask(message("hello")).await.unwrap();

    assert_eq!(reply.markdown(), UNRECOGNIZED);
}

#[tokio::test]
async fn a_message_every_match_declines_is_unrecognized() {
    let (help, mut help_heard) = listening("help", || Handling::Declined);
    let commands = Commands::spawn(Commands::new(vec![help]));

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

#[tokio::test]
async fn contents_list_everyones_commands_before_the_moderators_in_the_order_of_the_listeners() {
    let (tell, _tell_heard) = listening("help", || Handling::Contents(&[TELL]));
    let (register, _register_heard) = listening("help", || Handling::Contents(&[REGISTER, LINK]));
    let commands = Commands::spawn(Commands::new(vec![tell, register]));

    let reply = commands
        .ask(said_by(Role::Moderator, "help"))
        .await
        .unwrap();

    assert_eq!(
        reply.markdown(),
        "**Commands**\n- `tell`: hear about games\n- `link`: link accounts\n\n**Moderator commands**\n- `register`: register channels\n\nSend `help <command>` for details."
    );
}

#[tokio::test]
async fn a_member_is_shown_no_moderator_commands() {
    let (tell, _tell_heard) = listening("help", || Handling::Contents(&[TELL, REGISTER]));
    let commands = Commands::spawn(Commands::new(vec![tell]));

    let reply = commands.ask(message("help")).await.unwrap();

    assert_eq!(
        reply.markdown(),
        "**Commands**\n- `tell`: hear about games\n\nSend `help <command>` for details."
    );
}

#[tokio::test]
async fn a_page_is_answered_instead_of_the_contents() {
    let (tell, _tell_heard) = listening("help", || Handling::Contents(&[TELL]));
    let (schedule, _schedule_heard) = listening("help", || answers("schedule page"));
    let commands = Commands::spawn(Commands::new(vec![tell, schedule]));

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
