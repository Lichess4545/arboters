use kameo::actor::Spawn;
use serde_json::json;
use sqlx::PgPool;
use tokio::sync::mpsc;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::chat::{ChannelId, ChannelName, ChatUserId, MessageText, TopicName};
use crate::game_monitor::{http_client, http_client_without_redirects};
use crate::league_channels::{NewRegistration, Place, PostgresLeagueChannels};
use crate::testing::{Collector, alice_beat_bob, tag};

const GAMES: &str = "lonewolf games";

struct Harness {
    lichess: MockServer,
    game_links: ActorRef<GameLinks<PostgresLeagueChannels>>,
    handed: mpsc::UnboundedReceiver<GameState>,
    asked: mpsc::UnboundedReceiver<GameAsked>,
}

impl Harness {
    async fn start(pool: PgPool) -> Self {
        let lichess = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/game/export/g1abcdef"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "id": "g1", "rated": true, "variant": "standard", "speed": "classical",
                "status": "mate", "winner": "white",
                "players": {
                    "white": {"user": {"id": "alice"}, "rating": 1900},
                    "black": {"user": {"id": "bob"}, "rating": 1850},
                },
                "clock": {"initial": 2700, "increment": 45},
                "createdAt": 1_793_644_200_000_i64,
            })))
            .mount(&lichess)
            .await;
        let channels = PostgresLeagueChannels::new(pool);
        channels
            .register(NewRegistration {
                league: tag("lonewolf").monitored(),
                intent: Intent::Games,
                place: Place::Channel(ChannelName::try_new(GAMES).unwrap()),
                registered_by: ChatUserId(11),
            })
            .await
            .unwrap();
        let site = Url::parse(&lichess.uri()).unwrap();
        let api = lichess::Api::new(
            http_client().unwrap(),
            http_client_without_redirects().unwrap(),
            &site,
            None,
        );
        let (handing, handed) = mpsc::unbounded_channel();
        let (asking, asked) = mpsc::unbounded_channel();
        let (overhearing, mut overheard) = mpsc::unbounded_channel();
        let game_links = GameLinks::spawn((
            GameLinks::new(
                channels,
                api,
                site,
                Collector::spawn(Collector(handing)).recipient(),
                Some(Collector::spawn(Collector(asking)).recipient()),
            ),
            Collector::spawn(Collector(overhearing)).recipient::<Overhear>(),
        ));
        overheard.recv().await.unwrap();
        Self {
            lichess,
            game_links,
            handed,
            asked,
        }
    }

    async fn post(&self, channel: &str, text: &str) {
        self.game_links
            .ask(OverheardMessage {
                sender: ChatUserId(10),
                channel_id: ChannelId(1),
                channel: ChannelName::try_new(channel).unwrap(),
                topic: TopicName::try_new("round 3").unwrap(),
                text: MessageText::new(text.to_owned()),
            })
            .await
            .unwrap();
    }

    fn link(&self) -> String {
        format!("{}/game/g1abcdef", self.lichess.uri())
    }
}

#[sqlx::test]
async fn a_link_in_a_channel_registered_for_games_marks_its_game_asked_about_and_hands_it_to_the_monitor(
    pool: PgPool,
) {
    let mut harness = Harness::start(pool).await;

    harness
        .post(GAMES, &format!("gg <{}>", harness.link()))
        .await;

    assert_eq!(
        harness.asked.recv().await.unwrap(),
        GameAsked(alice_beat_bob().game.id)
    );
    assert_eq!(harness.handed.recv().await.unwrap(), alice_beat_bob());
}

#[sqlx::test]
async fn a_link_in_a_channel_not_registered_for_games_is_ignored(pool: PgPool) {
    let mut harness = Harness::start(pool).await;

    harness.post("general", &harness.link()).await;

    assert!(harness.handed.try_recv().is_err());
    assert!(
        harness
            .lichess
            .received_requests()
            .await
            .unwrap()
            .is_empty()
    );
}
