use kameo::Actor;
use kameo::actor::{ActorRef, Recipient};
use kameo::message::{Context, Message};

use crate::chat::{
    ChatUser, ChatUserId, Conversation, Joined, Messenger, OutgoingMessage, WatchJoins,
};
use crate::lichess;
use crate::telemetry::{actor_name, cause_of};

use super::{
    Accounts, ChatAccounts, Choice, EmailMatch, InboxUnavailable, LinkOutcome, Linking,
    LinkingProgress, LinkingStep, OpenLeagues, PageLink, PageLinks, Players, Slot, metrics,
};

fn unidentified_welcome(link: &PageLink) -> String {
    format!(
        "Welcome! To take part in the leagues, your Zulip account needs to be linked to your Lichess account, and we couldn't work out which Lichess account is yours. You can link it yourself by signing in with Lichess here: {}\nThe link expires in {}. For a new one, send me `link`. If that doesn't work, please reach out to the moderators.",
        link.url,
        link.expiry()
    )
}

fn not_linked_welcome(link: &PageLink) -> String {
    format!(
        "Welcome! To take part in the leagues, your Zulip account needs to be linked to your Lichess account, and we couldn't link it for you. You can link it yourself by signing in with Lichess here: {}\nThe link expires in {}. For a new one, send me `link`. If that doesn't work, please reach out to the moderators.",
        link.url,
        link.expiry()
    )
}

fn held_by_another_welcome(account: &lichess::UserId, link: &PageLink) -> String {
    format!(
        "Welcome! To take part in the leagues, your Zulip account needs to be linked to your Lichess account. The league site links `{account}` to someone else. Contact a moderator.\nTo link another Lichess account, sign in with Lichess here: {}\nThe link expires in {}. For a new one, send me `link`.",
        link.url,
        link.expiry()
    )
}

fn old_slack_account_welcome(account: &lichess::UserId, link: &PageLink) -> String {
    format!(
        "Welcome! To take part in the leagues, your Zulip account needs to be linked to your Lichess account. The league site still has an old Slack account for `{account}`. Contact a moderator to update it.\nTo link another Lichess account, sign in with Lichess here: {}\nThe link expires in {}. For a new one, send me `link`.",
        link.url,
        link.expiry()
    )
}

#[derive(Debug)]
pub struct Linker<A, P, C, M> {
    linking: Linking<A, C>,
    links: PageLinks<A>,
    players: P,
    open_leagues: OpenLeagues,
    messenger: M,
    progress: Recipient<LinkingProgress>,
}

enum Identity {
    Player(lichess::UserId),
    Unknown,
}

impl<A: Accounts, P: Players, C: ChatAccounts, M: Messenger> Linker<A, P, C, M> {
    #[must_use]
    pub const fn new(
        linking: Linking<A, C>,
        links: PageLinks<A>,
        players: P,
        open_leagues: OpenLeagues,
        messenger: M,
        progress: Recipient<LinkingProgress>,
    ) -> Self {
        Self {
            linking,
            links,
            players,
            open_leagues,
            messenger,
            progress,
        }
    }

    async fn welcome(&self, joined: Joined) {
        match self.identity_of(&joined).await {
            Ok(Identity::Player(player)) => {
                metrics::player_joined();
                self.link(&joined.user, &player).await;
            }
            Ok(Identity::Unknown) => {
                metrics::unknown_user_joined();
                self.ask_to_link(&joined.user, unidentified_welcome).await;
            }
            Err(error) => {
                metrics::joined_user_unchecked();
                tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = joined.user.id.0, "could not find the player of a user who joined");
                self.ask_to_link(&joined.user, unidentified_welcome).await;
            }
        }
    }

    async fn identity_of(&self, joined: &Joined) -> Result<Identity, P::Error> {
        let chat_user_id = joined.user.id.0;
        let Some(email) = &joined.email else {
            tracing::info!(
                chat_user_id,
                "a user joined whose real email the bot cannot see"
            );
            return Ok(Identity::Unknown);
        };
        match self.players.with_email(email).await? {
            EmailMatch::One(player) => Ok(Identity::Player(player)),
            EmailMatch::NoOne => {
                tracing::info!(chat_user_id, "no player has the email of a user who joined");
                Ok(Identity::Unknown)
            }
            EmailMatch::Several => {
                tracing::info!(
                    chat_user_id,
                    "more than one player has the email of a user who joined"
                );
                Ok(Identity::Unknown)
            }
        }
    }

    async fn ask_to_link(&self, user: &ChatUser, welcome: impl FnOnce(&PageLink) -> String) {
        let link = match self.links.new_link(user).await {
            Ok(link) => link,
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), chat_user_id = user.id.0, "could not open an account page for a user who joined unidentified");
                return;
            }
        };
        let conversation = Conversation::Direct { user_id: user.id };
        let welcome = OutgoingMessage::new(welcome(&link));
        if let Err(error) = self.messenger.send(&conversation, &welcome).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = user.id.0, "could not welcome a user who joined unidentified");
            return;
        }
        self.report(user.id, LinkingStep::SentLinkOnJoining).await;
    }

    async fn report(&self, chat_user: ChatUserId, step: LinkingStep) {
        let progress = LinkingProgress { chat_user, step };
        if let Err(error) = self.progress.tell(progress).await {
            tracing::warn!(error = %error, error.cause = cause_of(&error), chat_user_id = chat_user.0, "could not report how a user who joined was linked");
        }
    }

    async fn link(&self, user: &ChatUser, player: &lichess::UserId) {
        let open = self.open_leagues.now();
        let shared = Choice::SignedInAs(player.clone());
        match self
            .linking
            .link(user.id, &Slot::Shared, &shared, &open)
            .await
        {
            Ok(LinkOutcome::OwnedByAnother) => {
                tracing::info!(chat_user_id = user.id.0, lichess_user = %player, "the Lichess account of a user who joined is linked to someone else");
                self.ask_to_link(user, unidentified_welcome).await;
            }
            Ok(LinkOutcome::OwnedByAnotherOnLeagueSite(account)) => {
                tracing::info!(chat_user_id = user.id.0, lichess_user = %player, "the league site links the Lichess account of a user who joined to someone else");
                self.ask_to_link(user, |link| held_by_another_welcome(&account, link))
                    .await;
            }
            Ok(LinkOutcome::OldSlackAccountOnLeagueSite(account)) => {
                tracing::info!(chat_user_id = user.id.0, lichess_user = %player, "the league site still links the Lichess account of a user who joined to an old Slack account");
                self.ask_to_link(user, |link| old_slack_account_welcome(&account, link))
                    .await;
            }
            Ok(LinkOutcome::Linked(_) | LinkOutcome::AlreadyLinked) => {
                tracing::info!(chat_user_id = user.id.0, lichess_user = %player, "linked the shared account of a user who joined");
                self.report(user.id, LinkingStep::LinkedOnJoining).await;
            }
            Ok(LinkOutcome::NotOffered) => {
                tracing::info!(chat_user_id = user.id.0, lichess_user = %player, "the shared account of a user who joined was not offered for linking");
                self.ask_to_link(user, not_linked_welcome).await;
            }
            Ok(LinkOutcome::LeagueSiteUnavailable) => {
                tracing::info!(chat_user_id = user.id.0, lichess_user = %player, "the league site was unavailable to link a user who joined");
                self.ask_to_link(user, not_linked_welcome).await;
            }
            Err(error) => {
                tracing::error!(error = %error, error.cause = cause_of(&error), chat_user_id = user.id.0, lichess_user = %player, "could not link a user who joined to their Lichess account");
                self.ask_to_link(user, not_linked_welcome).await;
            }
        }
    }
}

impl<A: Accounts, P: Players, C: ChatAccounts, M: Messenger> Actor for Linker<A, P, C, M> {
    type Args = (Self, Recipient<WatchJoins>);
    type Error = InboxUnavailable;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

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

impl<A: Accounts, P: Players, C: ChatAccounts, M: Messenger> Message<Joined>
    for Linker<A, P, C, M>
{
    type Reply = ();

    async fn handle(&mut self, joined: Joined, _: &mut Context<Self, Self::Reply>) {
        self.welcome(joined).await;
    }
}

#[cfg(test)]
mod tests;
