use crate::chat::{ChannelName, TopicName};
use crate::game_monitor::League;

mod commands;
mod model;
mod postgres;

pub use commands::LeagueChannelCommands;
pub use model::{Intent, NewRegistration, Place, Registration, RegistrationId};
pub use postgres::PostgresLeagueChannels;

#[derive(Debug, thiserror::Error)]
#[error("league channels query failed")]
pub struct LeagueChannelsError(#[from] sqlx::Error);

pub trait LeagueChannels: Clone + Send + Sync + 'static {
    fn register(
        &self,
        registration: NewRegistration,
    ) -> impl Future<Output = Result<RegistrationId, LeagueChannelsError>> + Send;

    fn list(&self) -> impl Future<Output = Result<Vec<Registration>, LeagueChannelsError>> + Send;

    fn remove(
        &self,
        id: RegistrationId,
    ) -> impl Future<Output = Result<bool, LeagueChannelsError>> + Send;

    fn leagues_at(
        &self,
        channel: &ChannelName,
        topic: &TopicName,
        intent: Intent,
    ) -> impl Future<Output = Result<Vec<League>, LeagueChannelsError>> + Send;
}
