use sqlx::PgPool;

use super::*;
use crate::testing::tag;

const MODERATOR: ChatUserId = ChatUserId(11);

fn channel(name: &str) -> ChannelName {
    ChannelName::try_new(name).unwrap()
}

fn topic(name: &str) -> TopicName {
    TopicName::try_new(name).unwrap()
}

fn whole(channel_name: &str) -> Place {
    Place::Channel(channel(channel_name))
}

fn only(channel_name: &str, topic_name: &str) -> Place {
    Place::Topic {
        channel: channel(channel_name),
        topic: topic(topic_name),
    }
}

fn registration(league: &str, intent: Intent, place: Place) -> NewRegistration {
    NewRegistration {
        league: tag(league).monitored(),
        intent,
        place,
        registered_by: MODERATOR,
    }
}

async fn registered(pool: PgPool, registrations: Vec<NewRegistration>) -> PostgresLeagueChannels {
    let channels = PostgresLeagueChannels::new(pool);
    for new_registration in registrations {
        channels.register(new_registration).await.unwrap();
    }
    channels
}

async fn scheduling_at(
    channels: &PostgresLeagueChannels,
    channel_name: &str,
    topic_name: &str,
) -> Vec<String> {
    channels
        .leagues_at(
            &channel(channel_name),
            &topic(topic_name),
            Intent::Scheduling,
        )
        .await
        .unwrap()
        .iter()
        .map(|league| league.key.to_string())
        .collect()
}

#[sqlx::test]
async fn registrations_are_listed_by_place_and_removed_by_id(pool: PgPool) {
    let channels = registered(
        pool,
        vec![
            registration("lonewolf", Intent::Scheduling, only("lonewolf", "rounds")),
            registration("team4545", Intent::Games, whole("team4545")),
            registration("lonewolf", Intent::Scheduling, whole("lonewolf")),
        ],
    )
    .await;

    let listed = channels.list().await.unwrap();
    let summary: Vec<_> = listed
        .iter()
        .map(|registration| {
            (
                registration.league.key.to_string(),
                registration.intent,
                registration.place.clone(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            ("lonewolf".to_owned(), Intent::Scheduling, whole("lonewolf")),
            (
                "lonewolf".to_owned(),
                Intent::Scheduling,
                only("lonewolf", "rounds")
            ),
            ("team4545".to_owned(), Intent::Games, whole("team4545")),
        ]
    );
    let first = listed.first().unwrap().id;
    assert!(channels.remove(first).await.unwrap());
    assert!(!channels.remove(first).await.unwrap());
    assert_eq!(channels.list().await.unwrap().len(), 2);
}

#[sqlx::test]
async fn registering_the_same_place_twice_returns_the_same_id(pool: PgPool) {
    let channels = PostgresLeagueChannels::new(pool);

    let first = channels
        .register(registration(
            "lonewolf",
            Intent::Scheduling,
            whole("Lonewolf"),
        ))
        .await
        .unwrap();
    let again = channels
        .register(registration(
            "lonewolf",
            Intent::Scheduling,
            whole("lonewolf"),
        ))
        .await
        .unwrap();

    assert_eq!(first, again);
    assert_eq!(channels.list().await.unwrap().len(), 1);
}

#[sqlx::test]
async fn a_channels_registration_covers_its_topics_in_any_case(pool: PgPool) {
    let channels = registered(
        pool,
        vec![
            registration("lonewolf", Intent::Scheduling, whole("Scheduling")),
            registration("team4545", Intent::Scheduling, whole("scheduling")),
        ],
    )
    .await;

    assert_eq!(
        scheduling_at(&channels, "scheduling", "Round 3").await,
        ["lonewolf", "team4545"]
    );
}

#[sqlx::test]
async fn a_registered_topic_overrides_its_channel(pool: PgPool) {
    let channels = registered(
        pool,
        vec![
            registration("lonewolf", Intent::Scheduling, whole("scheduling")),
            registration("team4545", Intent::Scheduling, only("scheduling", "Team")),
            registration(
                "team4545",
                Intent::Games,
                only("scheduling", "announcements"),
            ),
        ],
    )
    .await;

    assert_eq!(
        scheduling_at(&channels, "scheduling", "team").await,
        ["team4545"]
    );
    assert_eq!(
        scheduling_at(&channels, "scheduling", "lone wolf").await,
        ["lonewolf"]
    );
    assert_eq!(
        scheduling_at(&channels, "scheduling", "announcements").await,
        ["lonewolf"]
    );
}

#[sqlx::test]
async fn another_intent_or_channel_is_not_a_scheduling_registration(pool: PgPool) {
    let channels = registered(
        pool,
        vec![
            registration("lonewolf", Intent::Games, whole("lonewolf")),
            registration("lonewolf", Intent::Games, only("scheduling", "lonewolf")),
            registration("team4545", Intent::Scheduling, whole("team4545")),
        ],
    )
    .await;

    assert_eq!(
        scheduling_at(&channels, "lonewolf", "games").await,
        Vec::<String>::new()
    );
    assert_eq!(
        scheduling_at(&channels, "scheduling", "lonewolf").await,
        Vec::<String>::new()
    );
}
