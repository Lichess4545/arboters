use kameo::actor::Spawn;
use sqlx::PgPool;

use super::*;
use crate::accounts::PostgresAccounts;
use crate::chat::{
    ChannelName, ChatUserId, CommandText, Conversation, FullName, MessageId, Revision, Role,
    TopicName,
};
use crate::commands::{Commands, UNRECOGNIZED};
use crate::heltour::{League, league};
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
            league("blindfold", "Blindfold League"),
            league("team4545", "Team 4545 League"),
            league("team4546", "Team 4546 League"),
        ],
    });
    let (_, listener) = RuleCommands::new(PostgresAccounts::new(pool), active_leagues).listen();
    Commands::spawn(Commands::new(vec![listener]))
}

fn said(sender: ChatUserId, text: &str) -> IncomingMessage {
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
        reply_to: Conversation::Topic {
            channel: ChannelName::try_new("moderators").unwrap(),
            topic: TopicName::try_new("rules").unwrap(),
        },
        text: CommandText::new(text),
    }
}

async fn reply(commands: &ActorRef<Commands>, message: IncomingMessage) -> String {
    commands.ask(message).await.unwrap().markdown().to_owned()
}

#[sqlx::test]
async fn a_moderator_sets_a_rule_and_hears_every_rule_now_in_effect_in_that_league(pool: PgPool) {
    let commands = started(pool);

    assert_eq!(
        reply(
            &commands,
            said(MODERATOR, "league Blindfold League accounts separate")
        )
        .await,
        "In `blindfold`, accounts are `separate` and unlinking is `forbidden`."
    );
    assert_eq!(
        reply(
            &commands,
            said(MODERATOR, "league blindfold unlinking allowed")
        )
        .await,
        "In `blindfold`, accounts are `separate` and unlinking is `allowed`."
    );
}

#[sqlx::test]
async fn league_rules_lists_the_leagues_with_rules_of_their_own_and_the_defaults(pool: PgPool) {
    let commands = started(pool);

    assert_eq!(
        reply(&commands, said(MODERATOR, "league rules")).await,
        "No league has rules of its own, so in every league accounts are `shared` and unlinking is `forbidden`."
    );
    reply(
        &commands,
        said(MODERATOR, "league blindfold accounts separate"),
    )
    .await;
    assert_eq!(
        reply(&commands, said(MODERATOR, "league rules")).await,
        "League rules:\n- In `blindfold`, accounts are `separate` and unlinking is `forbidden`\n\nIn every other league, accounts are `shared` and unlinking is `forbidden`."
    );
}

#[sqlx::test]
async fn an_edited_rule_sets_what_the_edit_says(pool: PgPool) {
    let commands = started(pool);
    let original = said(MODERATOR, "league blindfold accounts separate");
    reply(&commands, original.clone()).await;

    let edited = IncomingMessage {
        revision: Revision::Edited,
        text: CommandText::new("league blindfold accounts shared"),
        ..original
    };

    assert_eq!(
        reply(&commands, edited).await,
        "In `blindfold`, accounts are `shared` and unlinking is `forbidden`."
    );
}

#[sqlx::test]
async fn a_league_that_is_not_active_or_could_be_several_gets_no_rule(pool: PgPool) {
    let commands = started(pool);

    assert_eq!(
        reply(&commands, said(MODERATOR, "league blitz accounts separate")).await,
        "`blitz` is not an active league. The active leagues are `blindfold`, `team4545`, `team4546`."
    );
    assert_eq!(
        reply(
            &commands,
            said(MODERATOR, "league team454 accounts separate")
        )
        .await,
        "`team454` could be `team4545` or `team4546`. Write its tag."
    );
    assert!(
        reply(&commands, said(MODERATOR, "league rules"))
            .await
            .starts_with("No league has rules of its own")
    );
}

#[sqlx::test]
async fn members_cannot_set_or_list_rules_nor_hear_about_them(pool: PgPool) {
    let commands = started(pool);

    for text in [
        "league blindfold accounts separate",
        "league rules",
        "league",
    ] {
        assert_eq!(
            reply(&commands, said(MEMBER, text)).await,
            REFUSAL,
            "{text}"
        );
    }
    assert_eq!(reply(&commands, said(MEMBER, "help")).await, UNRECOGNIZED);
}

#[sqlx::test]
async fn a_moderator_asking_for_help_sees_the_league_line_and_its_page(pool: PgPool) {
    let commands = started(pool);

    assert!(
        reply(&commands, said(MODERATOR, "help"))
            .await
            .contains("- `league`: ")
    );
    assert!(
        reply(&commands, said(MODERATOR, "help league"))
            .await
            .contains("`league rules`")
    );
}

#[sqlx::test]
async fn a_league_command_a_moderator_gets_wrong_is_explained(pool: PgPool) {
    let commands = started(pool);

    assert_eq!(
        reply(&commands, said(MODERATOR, "league blindfold accounts")).await,
        MISTAKE
    );
}
