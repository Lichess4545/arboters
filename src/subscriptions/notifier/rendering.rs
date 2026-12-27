use std::collections::BTreeSet;

use url::Url;

use crate::chat::{OutgoingMessage, global_time, silent_mention};
use crate::game_monitor::{Decision, Difference, Draw, GameChange, VoidReason, Win};
use crate::heltour::{PairingResult, Refusal};
use crate::league_games::{Breach, GameReport, Notice, Outcome};
use crate::lichess::{Game, UserId};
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

pub fn render_report(report: &GameReport, lichess: &Url) -> OutgoingMessage {
    let league = &report.league_name;
    let game = &report.game;
    let link = game.id.link(lichess);
    let players = players(&game.white.user_id, &game.black.user_id);
    OutgoingMessage::new(match &report.notice {
        Notice::Warning(differences) => format!(
            "{players} will not count for **{league}**: it {}. If this is your league game, abort it and play it again with the league's settings. If it is not, ignore this message: {link}",
            terms(game, differences)
        ),
        Notice::Outcome(Outcome::Reported(result)) => format!(
            "Counted for **{league}**: {} {} {}: {link}",
            silent_mention(&game.white.user_id),
            score(*result),
            silent_mention(&game.black.user_id)
        ),
        Notice::Outcome(Outcome::Invalid(breach)) => format!(
            "Not counted for **{league}**: {players} {}. If this was a mistake, contact a moderator: {link}",
            breached(game, breach)
        ),
        Notice::Outcome(Outcome::Declined(refusal)) => format!(
            "Not counted for **{league}**: {}: {link}",
            declined(&players, *refusal)
        ),
        Notice::Outcome(Outcome::Failed) => format!(
            "Not yet counted for **{league}**: I couldn't report {players} to the league. A moderator can enter it by hand: {link}"
        ),
    })
}

const fn score(result: Option<PairingResult>) -> &'static str {
    match result {
        None => "vs",
        Some(PairingResult::WhiteWon) => "1-0",
        Some(PairingResult::BlackWon) => "0-1",
        Some(PairingResult::Draw) => "½-½",
    }
}

fn breached(game: &Game, breach: &Breach) -> String {
    match breach {
        Breach::Terms(differences) => terms(game, differences),
        Breach::Decision(decision) => ending(*decision).to_owned(),
        Breach::Void(VoidReason::Aborted) => "was aborted".to_owned(),
        Breach::Void(VoidReason::NeverStarted) => "never started".to_owned(),
    }
}

fn terms(game: &Game, differences: &BTreeSet<Difference>) -> String {
    differences
        .iter()
        .filter_map(|difference| broken_term(game, *difference))
        .collect::<Vec<_>>()
        .join(" and ")
}

const fn broken_term(game: &Game, difference: Difference) -> Option<&'static str> {
    match difference {
        Difference::WrongTimeControl => Some("has the wrong time control"),
        Difference::WrongVariant => Some("is the wrong variant"),
        Difference::WrongRatedSetting if game.rated => Some("is rated"),
        Difference::WrongRatedSetting => Some("is unrated"),
        Difference::ColorsFlipped => None,
    }
}

const fn ending(decision: Decision) -> &'static str {
    match decision {
        Decision::WhiteWon(Win::VictoryClaimed) | Decision::BlackWon(Win::VictoryClaimed) => {
            "ended with a claimed victory, which is not permitted"
        }
        Decision::WhiteWon(Win::CheatDetected) | Decision::BlackWon(Win::CheatDetected) => {
            "ended with cheat detection"
        }
        Decision::Drawn(Draw::PlayerLeft) => "ended when a player left",
        Decision::WhiteWon(Win::Unknown)
        | Decision::BlackWon(Win::Unknown)
        | Decision::Drawn(Draw::Unknown) => "has an unknown finish",
        Decision::WhiteWon(_) | Decision::BlackWon(_) | Decision::Drawn(_) => {
            "ended in a way that does not count"
        }
    }
}

fn declined(players: &str, refusal: Refusal) -> String {
    match refusal {
        Refusal::GameLinkConflict => {
            format!(
                "the league already has another game for {players}. If this game should count, contact a moderator"
            )
        }
        Refusal::ResultAlreadySet => {
            format!(
                "the league already has a result for {players}. If this game should count, contact a moderator"
            )
        }
        Refusal::NotFound => format!("the league has no pairing for {players}"),
        Refusal::NoMatchingRounds => format!("the league has no active round for {players}"),
        Refusal::Ambiguous => {
            format!("{players} matches more than one pairing. Please contact a moderator")
        }
    }
}

fn players(white: &UserId, black: &UserId) -> String {
    format!("{} vs {}", silent_mention(white), silent_mention(black))
}

#[cfg(test)]
mod tests;
