use url::Url;

use crate::chat::{OutgoingMessage, global_time};
use crate::game_monitor::{Decision, GameChange};
use crate::lichess::UserId;
use crate::scheduling::GameScheduled;

pub fn render(change: &GameChange, lichess: &Url) -> OutgoingMessage {
    let game = change.game();
    let link = game.id.link(lichess);
    let players = players(&game.white.user_id, &game.black.user_id);
    OutgoingMessage::new(match change {
        GameChange::Started(_) => format!("{players} has started: {link}"),
        GameChange::Decided { decision, .. } => match decision {
            Decision::WhiteWon(_) => format!("{players} is over. The result is 1-0: {link}"),
            Decision::BlackWon(_) => format!("{players} is over. The result is 0-1: {link}"),
            Decision::Drawn(_) => format!("{players} is over. The result is ½-½: {link}"),
        },
        GameChange::Void { .. } => format!("{players} was aborted: {link}"),
    })
}

pub fn render_scheduled(scheduled: &GameScheduled) -> OutgoingMessage {
    OutgoingMessage::new(format!(
        "{} is scheduled for {}",
        players(&scheduled.pairing.white, &scheduled.pairing.black),
        global_time(scheduled.at)
    ))
}

fn players(white: &UserId, black: &UserId) -> String {
    format!("@_**{white}** vs @_**{black}**")
}

#[cfg(test)]
mod tests;
