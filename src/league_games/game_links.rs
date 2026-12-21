use std::time::Duration;

use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::error::SendError;
use kameo::message::{Context, Message};
use url::Url;

use crate::chat::{Overhear, OverheardMessage};
use crate::league_channels::{Intent, LeagueChannels};
use crate::lichess::{self, GameId, GameState};
use crate::telemetry::{actor_name, cause_of};

use super::{GameAsked, metrics};

const GAME_EXPORT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
#[error("the game links could not overhear the inbox")]
pub struct InboxUnavailable(#[from] SendError<Overhear>);

#[derive(Debug)]
pub struct GameLinks<C> {
    channels: C,
    lichess: lichess::Api,
    site: Url,
    monitor: Recipient<GameState>,
    reporter: Option<Recipient<GameAsked>>,
}

impl<C: LeagueChannels> GameLinks<C> {
    #[must_use]
    pub const fn new(
        channels: C,
        lichess: lichess::Api,
        site: Url,
        monitor: Recipient<GameState>,
        reporter: Option<Recipient<GameAsked>>,
    ) -> Self {
        Self {
            channels,
            lichess,
            site,
            monitor,
            reporter,
        }
    }

    async fn overhear(&self, message: &OverheardMessage) {
        let Some(id) = GameId::first_linked_in(&message.text, &self.site) else {
            return;
        };
        if self.registered_for_games(message).await {
            self.hand_over(&id).await;
        } else {
            metrics::game_link_unfollowed();
        }
    }

    async fn registered_for_games(&self, message: &OverheardMessage) -> bool {
        match self
            .channels
            .leagues_at(&message.channel, &message.topic, Intent::Games)
            .await
        {
            Ok(leagues) => !leagues.is_empty(),
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), "could not look up the leagues registered for games");
                false
            }
        }
    }

    async fn hand_over(&self, id: &GameId) {
        let game = match self.lichess.game_export(id, GAME_EXPORT_TIMEOUT).await {
            Ok(game) => {
                metrics::game_link_taken();
                game
            }
            Err(error) => {
                metrics::game_link_unreadable();
                tracing::warn!(error = %error, error.cause = cause_of(&error), game_id = %id, "could not read a linked game from lichess");
                return;
            }
        };
        if let Some(reporter) = &self.reporter
            && let Err(error) = reporter.tell(GameAsked(game.game.id.clone())).await
        {
            tracing::warn!(error = %error, game_id = %id, "could not tell the reporter about a linked game");
        }
        if let Err(error) = self.monitor.tell(game).await {
            tracing::warn!(error = %error, game_id = %id, "could not hand a linked game to the game monitor");
        }
    }
}

impl<C: LeagueChannels> Actor for GameLinks<C> {
    type Args = (Self, Recipient<Overhear>);
    type Error = InboxUnavailable;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    async fn on_start(
        (game_links, inbox): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        inbox
            .tell(Overhear(actor_ref.recipient::<OverheardMessage>()))
            .await?;
        Ok(game_links)
    }
}

impl<C: LeagueChannels> Message<OverheardMessage> for GameLinks<C> {
    type Reply = ();

    async fn handle(&mut self, message: OverheardMessage, _: &mut Context<Self, Self::Reply>) {
        self.overhear(&message).await;
    }
}

#[cfg(test)]
mod tests;
