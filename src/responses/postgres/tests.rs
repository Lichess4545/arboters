use sqlx::PgPool;
use sqlx::migrate::Migrator;

use super::*;
use crate::chat::ChatUserId;

const MODERATOR: ChatUserId = ChatUserId(11);
const OTHER_MODERATOR: ChatUserId = ChatUserId(12);

static MIGRATOR: Migrator = sqlx::migrate!();
const BEFORE_LIVE_RESPONSES: i64 = 20_261_221_000_000;

fn phrase(text: &str) -> Phrase {
    Phrase::try_new(text).unwrap()
}

fn message(id: u64) -> Source {
    Source::Message(MessageId(id))
}

fn place(channel: u64, name: &str) -> ChannelTopic {
    ChannelTopic {
        channel: ChannelId(channel),
        name: TopicName::try_new(name).unwrap(),
    }
}

fn topic(channel: u64, name: &str) -> Source {
    Source::Topic(place(channel, name))
}

fn new_response(phrase_text: &str, source: Source) -> NewResponse {
    NewResponse {
        phrase: phrase(phrase_text),
        matching: Matching::AnyCase,
        extent: Extent::Anywhere,
        tagging: Tagging::Optional,
        source,
        bot: None,
        places: Vec::new(),
        added_by: MODERATOR,
    }
}

fn exact_response(phrase_text: &str, source: Source) -> NewResponse {
    NewResponse {
        matching: Matching::ExactCase,
        ..new_response(phrase_text, source)
    }
}

fn summary(responses: &[Response]) -> Vec<(&str, Matching, Source)> {
    responses
        .iter()
        .map(|response| {
            (
                response.phrase.as_str(),
                response.matching,
                response.source.clone(),
            )
        })
        .collect()
}

#[sqlx::test]
async fn responses_are_listed_by_phrase_in_any_case_then_in_the_order_they_were_added(
    pool: PgPool,
) {
    let responses = PostgresResponses::new(pool);
    for response in [
        new_response("rules", topic(7, "rules")),
        new_response("gg", message(2)),
        exact_response("GG", message(3)),
        new_response("gg", topic(7, "good games")),
    ] {
        responses.add(response).await.unwrap();
    }

    let listed = responses.list(None).await.unwrap();

    assert_eq!(
        summary(&listed),
        [
            ("gg", Matching::AnyCase, message(2)),
            ("GG", Matching::ExactCase, message(3)),
            ("gg", Matching::AnyCase, topic(7, "good games")),
            ("rules", Matching::AnyCase, topic(7, "rules")),
        ]
    );
}

#[sqlx::test]
async fn listing_a_phrase_lists_its_responses_in_any_case(pool: PgPool) {
    let responses = PostgresResponses::new(pool);
    for response in [
        new_response("rules", message(1)),
        new_response("gg", message(2)),
        exact_response("GG", topic(7, "games")),
    ] {
        responses.add(response).await.unwrap();
    }

    let listed = responses.list(Some(&phrase("Gg"))).await.unwrap();

    assert_eq!(
        summary(&listed),
        [
            ("gg", Matching::AnyCase, message(2)),
            ("GG", Matching::ExactCase, topic(7, "games")),
        ]
    );
}

#[sqlx::test]
async fn adding_the_same_message_to_the_phrase_in_another_case_keeps_its_response(pool: PgPool) {
    let responses = PostgresResponses::new(pool);
    let first = responses.add(new_response("gg", message(2))).await.unwrap();

    let again = responses
        .add(NewResponse {
            added_by: OTHER_MODERATOR,
            ..exact_response("GG", message(2))
        })
        .await
        .unwrap();

    assert_eq!(again, first);
    assert_eq!(
        summary(&responses.list(None).await.unwrap()),
        [("GG", Matching::ExactCase, message(2))]
    );
}

#[sqlx::test]
async fn adding_the_same_topic_in_another_case_keeps_its_response_and_takes_the_new_case(
    pool: PgPool,
) {
    let responses = PostgresResponses::new(pool);
    let first = responses
        .add(new_response("gg", topic(7, "games")))
        .await
        .unwrap();

    let again = responses
        .add(exact_response("GG", topic(7, "Games")))
        .await
        .unwrap();

    assert_eq!(again, first);
    assert_eq!(
        summary(&responses.list(None).await.unwrap()),
        [("GG", Matching::ExactCase, topic(7, "Games"))]
    );
}

#[sqlx::test]
async fn the_same_message_or_topic_can_answer_different_phrases(pool: PgPool) {
    let responses = PostgresResponses::new(pool);

    let gg = responses.add(new_response("gg", message(2))).await.unwrap();
    let wp = responses.add(new_response("wp", message(2))).await.unwrap();
    let rules = responses
        .add(new_response("rules", topic(7, "rules")))
        .await
        .unwrap();
    let help = responses
        .add(new_response("help", topic(7, "rules")))
        .await
        .unwrap();

    assert_ne!(gg, wp);
    assert_ne!(rules, help);
}

#[sqlx::test]
async fn removing_a_response_reports_whether_it_existed(pool: PgPool) {
    let responses = PostgresResponses::new(pool);
    let id = responses.add(new_response("gg", message(2))).await.unwrap();

    assert!(responses.remove(id).await.unwrap());
    assert!(!responses.remove(id).await.unwrap());
    assert_eq!(responses.list(None).await.unwrap(), []);
}

#[sqlx::test]
async fn following_a_topic_moves_its_responses_and_drops_those_whose_phrase_is_already_there(
    pool: PgPool,
) {
    let responses = PostgresResponses::new(pool);
    responses
        .add(new_response("rules", topic(7, "rules")))
        .await
        .unwrap();
    let exact_gg = responses
        .add(exact_response("GG", topic(7, "rules")))
        .await
        .unwrap();
    let gg_there = responses
        .add(new_response("gg", topic(9, "answers")))
        .await
        .unwrap();
    responses
        .add(new_response("help", topic(7, "help")))
        .await
        .unwrap();

    let moved = responses
        .follow(&place(7, "Rules"), &place(9, "answers"))
        .await
        .unwrap();

    assert_eq!(
        summary(&moved.moved),
        [("rules", Matching::AnyCase, topic(9, "answers"))]
    );
    assert_eq!(
        moved.dropped,
        [Dropped {
            id: exact_gg,
            kept: gg_there,
        }]
    );
    assert_eq!(
        summary(&responses.list(None).await.unwrap()),
        [
            ("gg", Matching::AnyCase, topic(9, "answers")),
            ("help", Matching::AnyCase, topic(7, "help")),
            ("rules", Matching::AnyCase, topic(9, "answers")),
        ]
    );
}

fn kept_to(places: Vec<Place>, source: Source) -> NewResponse {
    NewResponse {
        places,
        ..new_response("gg", source)
    }
}

#[sqlx::test]
async fn a_response_keeps_its_places_until_it_is_added_again(pool: PgPool) {
    let responses = PostgresResponses::new(pool);
    let first = vec![
        Place::Topic(place(7, "openings")),
        Place::Channel(ChannelId(8)),
    ];
    responses.add(kept_to(first, message(2))).await.unwrap();
    let saved = responses.list(None).await.unwrap();

    responses
        .add(kept_to(vec![Place::Channel(ChannelId(9))], message(2)))
        .await
        .unwrap();

    assert_eq!(
        saved[0].places,
        [
            Place::Topic(place(7, "openings")),
            Place::Channel(ChannelId(8))
        ]
    );
    assert_eq!(
        responses.list(None).await.unwrap()[0].places,
        [Place::Channel(ChannelId(9))]
    );
}

#[sqlx::test]
async fn following_a_topic_moves_the_places_that_name_it_and_drops_those_already_there(
    pool: PgPool,
) {
    let responses = PostgresResponses::new(pool);
    let kept = responses
        .add(kept_to(
            vec![Place::Topic(place(7, "openings"))],
            message(1),
        ))
        .await
        .unwrap();
    let both = responses
        .add(NewResponse {
            places: vec![
                Place::Topic(place(7, "Openings")),
                Place::Topic(place(9, "theory")),
            ],
            ..new_response("wp", message(2))
        })
        .await
        .unwrap();

    let followed = responses
        .follow(&place(7, "openings"), &place(9, "theory"))
        .await
        .unwrap();

    let ids: Vec<ResponseId> = followed.moved.iter().map(|response| response.id).collect();
    assert_eq!(ids, [kept, both]);
    assert_eq!(
        followed
            .moved
            .iter()
            .map(|response| response.places.clone())
            .collect::<Vec<_>>(),
        [
            vec![Place::Topic(place(9, "theory"))],
            vec![Place::Topic(place(9, "theory"))]
        ]
    );
}

#[sqlx::test]
async fn following_a_rename_of_only_the_case_keeps_every_response(pool: PgPool) {
    let responses = PostgresResponses::new(pool);
    responses
        .add(new_response("rules", topic(7, "rules")))
        .await
        .unwrap();

    let moved = responses
        .follow(&place(7, "rules"), &place(7, "Rules"))
        .await
        .unwrap();

    assert_eq!(
        summary(&moved.moved),
        [("rules", Matching::AnyCase, topic(7, "Rules"))]
    );
}

#[sqlx::test(migrations = false)]
async fn migrating_keeps_each_saved_copy_as_a_response_to_its_message(pool: PgPool) {
    MIGRATOR.run_to(BEFORE_LIVE_RESPONSES, &pool).await.unwrap();
    sqlx::query(
        "INSERT INTO responses (id, phrase, matching, markdown, source_message_id, added_by_user_id)
         OVERRIDING SYSTEM VALUE
         VALUES (3, 'gg', 'any_case', 'Good game!', 1234, 11),
                (5, 'GG', 'exact_case', 'GG WP!', 1235, 11)",
    )
    .execute(&pool)
    .await
    .unwrap();

    MIGRATOR.run(&pool).await.unwrap();

    let listed = PostgresResponses::new(pool).list(None).await.unwrap();
    assert_eq!(
        listed
            .iter()
            .map(|response| (response.id, response.source.clone()))
            .collect::<Vec<_>>(),
        [
            (ResponseId(3), message(1234)),
            (ResponseId(5), message(1235))
        ]
    );
}

#[sqlx::test]
async fn a_response_keeps_whether_it_answers_only_a_whole_message(pool: PgPool) {
    let responses = PostgresResponses::new(pool);
    responses
        .add(NewResponse {
            extent: Extent::WholeMessage,
            ..new_response("elo", message(2))
        })
        .await
        .unwrap();

    let listed = responses.list(None).await.unwrap();

    assert_eq!(listed[0].extent, Extent::WholeMessage);
}

#[sqlx::test]
async fn a_response_keeps_whether_it_answers_only_when_tagged(pool: PgPool) {
    let responses = PostgresResponses::new(pool);
    responses
        .add(NewResponse {
            tagging: Tagging::Required,
            ..new_response("gg", message(2))
        })
        .await
        .unwrap();

    let listed = responses.list(None).await.unwrap();

    assert_eq!(listed[0].tagging, Tagging::Required);
}
