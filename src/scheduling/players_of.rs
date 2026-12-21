use crate::chat::ChatUserId;
use crate::game_monitor::League;
use crate::lichess;

pub trait PlayersOf: Send + Sync + 'static {
    type Error: std::error::Error + Send + Sync + 'static;

    fn player(
        &self,
        chat_user: ChatUserId,
        league: &League,
    ) -> impl Future<Output = Result<Option<lichess::UserId>, Self::Error>> + Send;
}
