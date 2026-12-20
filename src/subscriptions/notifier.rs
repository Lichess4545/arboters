mod rendering;

use std::convert::Infallible;

use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::message::{Context, Message, StreamMessage};
use tokio::sync::broadcast;
use url::Url;

use crate::chat::{Messenger, OutgoingMessage};
use crate::game_monitor::{self, GameEvent};
use crate::heltour::league;
use crate::lichess;
use crate::scheduling::GameScheduled;
use crate::telemetry::{actor_name, cause_of, listed};

use super::{Event, Subscriptions};
use rendering::{render, render_scheduled};

#[derive(Debug)]
pub struct Notifier<R, M> {
    subscriptions: R,
    messenger: M,
    lichess: Url,
}

impl<R: Subscriptions, M: Messenger> Notifier<R, M> {
    #[must_use]
    pub const fn new(subscriptions: R, messenger: M, lichess: Url) -> Self {
        Self {
            subscriptions,
            messenger,
            lichess,
        }
    }

    async fn notify(&self, event: &GameEvent) {
        let tags: Vec<_> = event
            .leagues()
            .into_iter()
            .filter_map(league::Tag::of_monitored)
            .collect();
        if tags.is_empty() {
            return;
        }
        let leagues: Vec<_> = tags.iter().collect();
        let notification = render(&event.change, &self.lichess);
        self.tell_subscribers(
            &leagues,
            event.kind().into(),
            event.game().user_ids(),
            &notification,
        )
        .await;
    }

    async fn notify_scheduled(&self, scheduled: &GameScheduled) {
        let Some(tag) = league::Tag::of_monitored(&scheduled.league) else {
            return;
        };
        let players = [&scheduled.pairing.white, &scheduled.pairing.black];
        self.tell_subscribers(
            &[&tag],
            Event::Scheduled,
            players,
            &render_scheduled(scheduled),
        )
        .await;
    }

    async fn tell_subscribers(
        &self,
        leagues: &[&league::Tag],
        event: Event,
        [white, black]: [&lichess::UserId; 2],
        notification: &OutgoingMessage,
    ) {
        let targets = match self
            .subscriptions
            .targets_for(leagues, event, [white, black])
            .await
        {
            Ok(targets) => targets,
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), subscription_event = ?event, leagues = listed(leagues.iter().map(|tag| tag.monitored())), %white, %black, "could not look up notification targets");
                return;
            }
        };
        for target in &targets {
            match self.messenger.send(target, notification).await {
                Ok(()) => {
                    tracing::debug!(subscription_event = ?event, %white, %black, conversation = ?target, "notification delivered");
                }
                Err(error) => tracing::warn!(
                    error = %error,
                    error.cause = cause_of(&error),
                    subscription_event = ?event,
                    %white,
                    %black,
                    conversation = ?target,
                    "notification delivery failed"
                ),
            }
        }
    }
}

impl<R: Subscriptions, M: Messenger> Actor for Notifier<R, M> {
    type Args = (Self, broadcast::Receiver<GameEvent>);
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        (notifier, events): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        actor_ref.attach_stream(game_monitor::event_stream(events), (), ());
        std::future::ready(Ok(notifier))
    }
}

impl<R: Subscriptions, M: Messenger> Message<StreamMessage<GameEvent, (), ()>> for Notifier<R, M> {
    type Reply = ();

    async fn handle(
        &mut self,
        message: StreamMessage<GameEvent, (), ()>,
        _: &mut Context<Self, Self::Reply>,
    ) {
        if let StreamMessage::Next(event) = message {
            self.notify(&event).await;
        }
    }
}

impl<R: Subscriptions, M: Messenger> Message<GameScheduled> for Notifier<R, M> {
    type Reply = ();

    async fn handle(&mut self, scheduled: GameScheduled, _: &mut Context<Self, Self::Reply>) {
        self.notify_scheduled(&scheduled).await;
    }
}

#[cfg(test)]
mod tests;
