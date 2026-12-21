use sqlx::PgPool;

use super::*;
use crate::commands::UNRECOGNIZED;
use crate::league_channels::PostgresLeagueChannels;
use crate::testing::{
    MEMBER, MODERATOR, StartedCommands, active_leagues, commands, direct, edited, heltour_league,
    reply, said, topic,
};

fn started(pool: PgPool) -> StartedCommands {
    let active_leagues = active_leagues(vec![
        heltour_league("lonewolf", "Lone Wolf", None),
        heltour_league("team4545", "Team 4545 League", None),
        heltour_league("team4546", "Team 4546 League", None),
    ]);
    let (_, listener) =
        LeagueChannelCommands::new(PostgresLeagueChannels::new(pool.clone()), active_leagues)
            .listen();
    commands(vec![listener], pool)
}

fn said_here(sender: ChatUserId, text: &str) -> IncomingMessage {
    said(sender, topic("lonewolf", "round 3"), text)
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

    assert_eq!(
        reply(
            &commands,
            edited(
                &original,
                "register this channel for scheduling in lonewolf"
            )
        )
        .await,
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
            said(
                MODERATOR,
                direct(MODERATOR),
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
