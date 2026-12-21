use kameo::actor::Spawn;
use sqlx::PgPool;

use super::*;
use crate::chat::{ChannelName, CommandText, FullName, Revision, Role, TopicName};
use crate::commands::{Commands, UNRECOGNIZED};
use crate::heltour::{League, league};
use crate::league_channels::PostgresLeagueChannels;
use crate::lichess::Variant;
use crate::testing::tag;

const MEMBER: ChatUserId = ChatUserId(10);
const MODERATOR: ChatUserId = ChatUserId(11);

fn league(tag_name: &str, name: &str) -> League {
    League {
        tag: tag(tag_name),
        name: league::Name::try_new(name).unwrap(),
        time_control: None,
        variant: Variant::Standard,
        rated: true,
    }
}

fn started(pool: PgPool) -> ActorRef<Commands> {
    let (_, active_leagues) = watch::channel(ActiveLeagues {
        leagues: vec![
            league("lonewolf", "Lone Wolf"),
            league("team4545", "Team 4545 League"),
            league("team4546", "Team 4546 League"),
        ],
    });
    let (_, listener) =
        LeagueChannelCommands::new(PostgresLeagueChannels::new(pool), active_leagues).listen();
    Commands::spawn(Commands::new(vec![listener]))
}

fn scheduling_topic() -> Conversation {
    Conversation::Topic {
        channel: ChannelName::try_new("lonewolf").unwrap(),
        topic: TopicName::try_new("round 3").unwrap(),
    }
}

fn message(sender: ChatUserId, reply_to: Conversation, text: &str) -> IncomingMessage {
    IncomingMessage {
        id: MessageId(1),
        revision: Revision::Original,
        sender,
        sender_name: FullName::try_new(format!("User {}", sender.0)).unwrap(),
        role: if sender == MODERATOR {
            Role::Moderator
        } else {
            Role::Member
        },
        reply_to,
        text: CommandText::new(text),
    }
}

fn said_here(sender: ChatUserId, text: &str) -> IncomingMessage {
    message(sender, scheduling_topic(), text)
}

async fn reply(commands: &ActorRef<Commands>, message: IncomingMessage) -> String {
    commands.ask(message).await.unwrap().markdown().to_owned()
}

#[sqlx::test]
async fn a_moderator_registers_the_channel_or_the_topic_where_they_say_it(pool: PgPool) {
    let commands = started(pool);

    assert_eq!(
        reply(
            &commands,
            said_here(
                MODERATOR,
                "register this channel for scheduling in lonewolf"
            )
        )
        .await,
        "Registration `1`: #**lonewolf** for scheduling in lonewolf."
    );
    assert_eq!(
        reply(
            &commands,
            IncomingMessage {
                id: MessageId(2),
                ..said_here(MODERATOR, "register this topic for games in Lone Wolf")
            }
        )
        .await,
        "Registration `2`: #**lonewolf>round 3** for games in lonewolf."
    );
}

#[sqlx::test]
async fn registrations_are_listed_and_removed(pool: PgPool) {
    let commands = started(pool);
    reply(
        &commands,
        said_here(
            MODERATOR,
            "register this channel for scheduling in lonewolf",
        ),
    )
    .await;

    assert_eq!(
        reply(&commands, said_here(MODERATOR, "registration list")).await,
        "Registrations:\n- `1`: #**lonewolf** for scheduling in lonewolf"
    );
    assert_eq!(
        reply(&commands, said_here(MODERATOR, "registration remove 1")).await,
        "Removed registration `1`."
    );
    assert_eq!(
        reply(&commands, said_here(MODERATOR, "registration remove 1")).await,
        "There is no registration `1`. Use `registration list` to see the ids."
    );
    assert_eq!(
        reply(&commands, said_here(MODERATOR, "registration list")).await,
        "No channel or topic is registered with a league."
    );
}

#[sqlx::test]
async fn an_edited_registration_replaces_the_one_it_made(pool: PgPool) {
    let commands = started(pool);
    let original = said_here(
        MODERATOR,
        "register this channel for scheduling in team4545",
    );
    reply(&commands, original.clone()).await;

    let edited = IncomingMessage {
        revision: Revision::Edited,
        text: CommandText::new("register this channel for scheduling in lonewolf"),
        ..original
    };

    assert_eq!(
        reply(&commands, edited).await,
        "Registration `2`: #**lonewolf** for scheduling in lonewolf. It replaces registration `1`."
    );
    assert_eq!(
        reply(&commands, said_here(MODERATOR, "registration list")).await,
        "Registrations:\n- `2`: #**lonewolf** for scheduling in lonewolf"
    );
}

#[sqlx::test]
async fn members_cannot_register_or_list(pool: PgPool) {
    let commands = started(pool);

    for text in [
        "register this channel for scheduling in lonewolf",
        "registration list",
    ] {
        assert_eq!(reply(&commands, said_here(MEMBER, text)).await, REFUSAL);
    }
    for text in ["help", "help register"] {
        assert_eq!(
            reply(&commands, said_here(MEMBER, text)).await,
            UNRECOGNIZED,
            "{text}"
        );
    }
}

#[sqlx::test]
async fn a_direct_message_has_no_channel_to_register(pool: PgPool) {
    let commands = started(pool);

    assert_eq!(
        reply(
            &commands,
            message(
                MODERATOR,
                Conversation::Direct { user_id: MODERATOR },
                "register this channel for scheduling in lonewolf"
            )
        )
        .await,
        "Send `register` in the channel or topic you want to register."
    );
}

#[sqlx::test]
async fn a_league_that_is_not_active_or_could_be_several_is_not_registered(pool: PgPool) {
    let commands = started(pool);

    assert_eq!(
        reply(
            &commands,
            said_here(MODERATOR, "register this channel for scheduling in blitz")
        )
        .await,
        "`blitz` is not an active league. The active leagues are `lonewolf`, `team4545`, `team4546`."
    );
    assert_eq!(
        reply(
            &commands,
            said_here(MODERATOR, "register this channel for scheduling in team454")
        )
        .await,
        "`team454` could be `team4545` or `team4546`. Write its tag."
    );
    assert_eq!(
        reply(&commands, said_here(MODERATOR, "registration list")).await,
        "No channel or topic is registered with a league."
    );
}

#[sqlx::test]
async fn a_moderator_asking_for_help_sees_the_register_line_and_its_page(pool: PgPool) {
    let commands = started(pool);

    assert!(
        reply(&commands, said_here(MODERATOR, "help"))
            .await
            .contains("- `register`: ")
    );
    for text in ["help register", "help registration"] {
        let page = reply(&commands, said_here(MODERATOR, text)).await;
        assert!(page.contains("`registration list`"), "{text}");
        assert!(page.contains("See `help schedule`."), "{text}");
    }
}

#[sqlx::test]
async fn other_commands_are_unrecognized(pool: PgPool) {
    let commands = started(pool);

    assert_eq!(
        reply(
            &commands,
            said_here(MODERATOR, "tell me when a game starts in lonewolf")
        )
        .await,
        UNRECOGNIZED
    );
}
