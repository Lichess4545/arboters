use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::message::{Context, Message};

use crate::chat::{ChatUserId, Conversation, Joined, Messenger, OutgoingMessage, WatchJoins};
use crate::lichess;

use super::{Accounts, EmailMatch, InboxUnavailable, OpenLeagues, Players};

const UNIDENTIFIED_WELCOME: &str = "Welcome! To take part in the leagues, your Zulip account needs to be linked to your Lichess account, and we couldn't work out which Lichess account is yours. Please reach out to the moderators.";

#[derive(Debug)]
pub struct Linker<A, P, M> {
    accounts: A,
    players: P,
    open_leagues: OpenLeagues,
    messenger: M,
}

enum Identity {
    Player(lichess::UserId),
    Unknown,
}

impl<A: Accounts, P: Players, M: Messenger> Linker<A, P, M> {
    #[must_use]
    pub const fn new(accounts: A, players: P, open_leagues: OpenLeagues, messenger: M) -> Self {
        Self {
            accounts,
            players,
            open_leagues,
            messenger,
        }
    }

    async fn welcome(&self, joined: Joined) {
        match self.identity_of(&joined).await {
            Ok(Identity::Player(player)) => self.link_or_ask(joined.user, &player).await,
            Ok(Identity::Unknown) => self.ask_to_reach_the_moderators(joined.user).await,
            Err(error) => {
                tracing::warn!(error = %error, cause = ?std::error::Error::source(&error), user = joined.user.0, "could not find the player of a user who joined");
            }
        }
    }

    async fn identity_of(&self, joined: &Joined) -> Result<Identity, P::Error> {
        let user = joined.user.0;
        let Some(email) = &joined.email else {
            tracing::info!(user, "a user joined whose real email the bot cannot see");
            return Ok(Identity::Unknown);
        };
        match self.players.with_email(email).await? {
            EmailMatch::One(player) => Ok(Identity::Player(player)),
            EmailMatch::NoOne => {
                tracing::info!(user, "no player has the email of a user who joined");
                Ok(Identity::Unknown)
            }
            EmailMatch::Several => {
                tracing::info!(
                    user,
                    "more than one player has the email of a user who joined"
                );
                Ok(Identity::Unknown)
            }
        }
    }

    async fn ask_to_reach_the_moderators(&self, user: ChatUserId) {
        let conversation = Conversation::Direct { user_id: user };
        let welcome = OutgoingMessage::new(UNIDENTIFIED_WELCOME.to_owned());
        if let Err(error) = self.messenger.send(&conversation, &welcome).await {
            tracing::warn!(error = %error, cause = %error.cause, user = user.0, "could not welcome a user who joined unidentified");
        }
    }

    async fn link_or_ask(&self, user: ChatUserId, player: &lichess::UserId) {
        if self.link(user, player).await == Some(0) && self.has_no_accounts(user).await {
            tracing::info!(user = user.0, lichess = %player, "no league was open to link a user who joined");
            self.ask_to_reach_the_moderators(user).await;
        }
    }

    async fn link(&self, user: ChatUserId, player: &lichess::UserId) -> Option<u64> {
        match self
            .accounts
            .fill(user, &self.open_leagues.now(), player)
            .await
        {
            Ok(filled) => {
                tracing::info!(user = user.0, lichess = %player, filled, "linked a user who joined to their Lichess account in the open leagues");
                Some(filled)
            }
            Err(error) => {
                tracing::error!(error = %error, cause = ?std::error::Error::source(&error), user = user.0, lichess = %player, "could not link a user who joined to their Lichess account");
                None
            }
        }
    }

    async fn has_no_accounts(&self, user: ChatUserId) -> bool {
        match self.accounts.linked(user).await {
            Ok(linked) => linked.is_empty(),
            Err(error) => {
                tracing::error!(error = %error, cause = ?std::error::Error::source(&error), user = user.0, "could not look up the Lichess accounts of a user who joined");
                false
            }
        }
    }
}

impl<A: Accounts, P: Players, M: Messenger> Actor for Linker<A, P, M> {
    type Args = (Self, Recipient<WatchJoins>);
    type Error = InboxUnavailable;

    async fn on_start(
        (linker, inbox): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> Result<Self, Self::Error> {
        inbox
            .tell(WatchJoins(actor_ref.recipient::<Joined>()))
            .await?;
        Ok(linker)
    }
}

impl<A: Accounts, P: Players, M: Messenger> Message<Joined> for Linker<A, P, M> {
    type Reply = ();

    async fn handle(&mut self, joined: Joined, _: &mut Context<Self, Self::Reply>) {
        self.welcome(joined).await;
    }
}

#[cfg(test)]
mod tests;
