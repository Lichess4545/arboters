use kameo::actor::Spawn;
use sqlx::PgPool;

use super::*;
use crate::accounts::PostgresAccounts;
use crate::chat::{
    ChannelName, ChatUserId, CommandText, Conversation, FullName, MessageId, Revision, Role,
    TopicName,
};
use crate::commands::Commands;
use crate::heltour::{League, league};
use crate::lichess::Variant;
use crate::testing::{CLASSICAL_CLOCK, tag};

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
            League {
                time_control: Some(CLASSICAL_CLOCK),
                ..league("team4545", "Team 4545 League")
            },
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
async fn members_cannot_set_or_list_rules_nor_see_their_help(pool: PgPool) {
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
    for text in ["help", "help league"] {
        let contents = reply(&commands, said(MEMBER, text)).await;
        assert!(contents.contains("- `leagues`: "), "{contents}");
        assert!(!contents.contains("- `league`: "), "{contents}");
    }
}

#[sqlx::test]
async fn anyone_hears_the_active_leagues_with_their_rules(pool: PgPool) {
    let commands = started(pool);
    reply(
        &commands,
        said(MODERATOR, "league blindfold accounts separate"),
    )
    .await;
    reply(
        &commands,
        said(MODERATOR, "league blindfold unlinking allowed"),
    )
    .await;

    assert_eq!(
        reply(&commands, said(MEMBER, "leagues")).await,
        "**Leagues**\n\
         - **Blindfold League** `blindfold`, separate account, unlinking allowed\n\
         - **Team 4545 League** `team4545`, 45+45, shared account, unlinking forbidden\n\
         - **Team 4546 League** `team4546`, shared account, unlinking forbidden"
    );
    assert!(
        reply(&commands, said(MEMBER, "help leagues"))
            .await
            .starts_with("**Leagues**")
    );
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
