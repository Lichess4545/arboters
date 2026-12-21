use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::message::{Context, Message};

use crate::accounts::LinkingProgress;
use crate::chat::{ChatUserId, JoinAnnounced, MessageId, Reactions, WatchJoinAnnouncements};
use crate::telemetry::{actor_name, cause_of};

use super::{InboxUnavailable, Linking, SignUp, SignUps, metrics};

#[derive(Debug)]
pub struct Reactor<S, R> {
    sign_ups: S,
    reactions: R,
}

impl<S: SignUps, R: Reactions> Reactor<S, R> {
    #[must_use]
    pub const fn new(sign_ups: S, reactions: R) -> Self {
        Self {
            sign_ups,
            reactions,
        }
    }

    async fn announced(&self, announced: JoinAnnounced) {
        let Some(sign_up) = self.sign_up(announced.user).await else {
            return;
        };
        self.record(announced.user, sign_up.announced(announced.announcement))
            .await;
    }

    async fn progressed(&self, progress: LinkingProgress) {
        let Some(sign_up) = self.sign_up(progress.chat_user).await else {
            return;
        };
        if let Some(sign_up) = sign_up.after(progress.step) {
            self.record(progress.chat_user, sign_up).await;
        }
    }

    async fn sign_up(&self, user: ChatUserId) -> Option<SignUp> {
        self.sign_ups
            .sign_up(user)
            .await
            .inspect_err(|error| {
                tracing::error!(error = %error, error.cause = cause_of(error), chat_user_id = user.0, "could not read the sign-up of a user who joined");
            })
            .ok()
    }

    async fn record(&self, user: ChatUserId, sign_up: SignUp) {
        if let Err(error) = self.sign_ups.save(user, sign_up).await {
            tracing::error!(error = %error, error.cause = cause_of(&error), chat_user_id = user.0, "could not save the sign-up of a user who joined");
            return;
        }
        if let Some((announcement, linking)) = sign_up.shown() {
            self.show(user, announcement, linking).await;
        }
    }

    async fn show(&self, user: ChatUserId, announcement: MessageId, linking: Linking) {
        for emoji in linking.removed() {
            if let Err(error) = self.reactions.unreact(announcement, *emoji).await {
                tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = user.0, zulip_message_id = announcement.0, "could not remove a reaction from the announcement of a user who joined");
            }
        }
        for emoji in linking.added() {
            if let Err(error) = self.reactions.react(announcement, *emoji).await {
                tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = user.0, zulip_message_id = announcement.0, "could not react on the announcement of a user who joined");
            }
        }
        metrics::shown(linking);
        tracing::info!(
            chat_user_id = user.0,
            zulip_message_id = announcement.0,
            "showed how a user who joined was linked"
        );
    }
}

impl<S: SignUps, R: Reactions> Actor for Reactor<S, R> {
    type Args = (Self, Recipient<WatchJoinAnnouncements>);
    type Error = InboxUnavailable;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    async fn on_start(
        (reactor, inbox): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        inbox
            .tell(WatchJoinAnnouncements(
                actor_ref.recipient::<JoinAnnounced>(),
            ))
            .await?;
        Ok(reactor)
    }
}

impl<S: SignUps, R: Reactions> Message<JoinAnnounced> for Reactor<S, R> {
    type Reply = ();

    async fn handle(&mut self, announced: JoinAnnounced, _: &mut Context<Self, Self::Reply>) {
        self.announced(announced).await;
    }
}

impl<S: SignUps, R: Reactions> Message<LinkingProgress> for Reactor<S, R> {
    type Reply = ();

    async fn handle(&mut self, progress: LinkingProgress, _: &mut Context<Self, Self::Reply>) {
        self.progressed(progress).await;
    }
}

#[cfg(test)]
mod tests;
