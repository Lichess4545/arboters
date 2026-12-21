use super::*;
use crate::game_monitor::{Difference, Draw, VoidReason, Win};
use crate::heltour::{PairingResult, Refusal, league};
use crate::league_games::{Breach, GameReport, Notice, Outcome};
use crate::lichess;
use crate::testing::{alice_vs_bob, tag};

fn lichess() -> Url {
    lichess::Config::default().base_url
}

fn decided(decision: Decision) -> String {
    rendered(&GameChange::Decided {
        game: alice_vs_bob("abcd1234"),
        decision,
    })
}

fn void(reason: VoidReason) -> String {
    rendered(&GameChange::Void {
        game: alice_vs_bob("abcd1234"),
        reason,
    })
}

fn rendered(change: &GameChange) -> String {
    render(change, &lichess()).markdown().to_owned()
}

#[test]
fn a_started_game_announces_white_vs_black_and_the_game_link() {
    assert_eq!(
        render(&GameChange::Started(alice_vs_bob("abcd1234")), &lichess()).markdown(),
        "@_**alice** vs @_**bob** has started: https://lichess.org/game/abcd1234"
    );
}

#[test]
fn a_finished_game_with_a_result_announces_its_chess_score() {
    assert_eq!(
        decided(Decision::WhiteWon(Win::Checkmate)),
        "@_**alice** vs @_**bob** is over. The result is 1-0: https://lichess.org/game/abcd1234"
    );
    assert_eq!(
        decided(Decision::BlackWon(Win::Resignation)),
        "@_**alice** vs @_**bob** is over. The result is 0-1: https://lichess.org/game/abcd1234"
    );
    assert_eq!(
        decided(Decision::Drawn(Draw::AgreementOrRule)),
        "@_**alice** vs @_**bob** is over. The result is ½-½: https://lichess.org/game/abcd1234"
    );
}

#[test]
fn an_aborted_game_is_announced_as_aborted() {
    assert_eq!(
        void(VoidReason::Aborted),
        "@_**alice** vs @_**bob** was aborted: https://lichess.org/game/abcd1234"
    );
}

#[test]
fn the_game_link_points_at_the_configured_lichess_site() {
    let local = Url::parse("http://localhost:9663").unwrap();
    assert_eq!(
        render(&GameChange::Started(alice_vs_bob("abcd1234")), &local).markdown(),
        "@_**alice** vs @_**bob** has started: http://localhost:9663/game/abcd1234"
    );
}

#[test]
fn a_scheduled_game_announces_white_vs_black_and_the_time() {
    let scheduled = GameScheduled {
        league: tag("classical").monitored(),
        pairing: crate::scheduling::Pairing {
            white: crate::testing::user_id("alice"),
            black: crate::testing::user_id("bob"),
        },
        at: time::macros::datetime!(2026-11-11 18:00 UTC),
    };

    assert_eq!(
        render_scheduled(&scheduled).markdown(),
        "@_**alice** vs @_**bob** is scheduled for <time:2026-11-11T18:00:00+00:00>"
    );
}

fn reported(notice: Notice) -> String {
    let report = GameReport {
        game: alice_vs_bob("abcd1234"),
        league: tag("classical").monitored(),
        league_name: league::Name::try_new("Classical League").unwrap(),
        notice,
    };
    render_report(&report, &lichess()).markdown().to_owned()
}

#[test]
fn a_warning_names_the_league_and_the_settings_the_game_breaks() {
    assert_eq!(
        reported(Notice::Warning(
            [Difference::WrongTimeControl, Difference::WrongRatedSetting].into()
        )),
        "@_**alice** vs @_**bob** will not count for **Classical League**: it has the wrong time control and is rated. If this is your league game, abort it and play it again with the league's settings. If it is not, ignore this message: https://lichess.org/game/abcd1234"
    );
}

#[test]
fn a_report_says_whether_the_game_counted_for_the_league_and_why() {
    let link = "https://lichess.org/game/abcd1234";
    for (outcome, expected) in [
        (
            Outcome::Reported(Some(PairingResult::Draw)),
            format!("Counted for **Classical League**: @_**alice** ½-½ @_**bob**: {link}"),
        ),
        (
            Outcome::Invalid(Breach::Terms(
                [Difference::WrongTimeControl, Difference::WrongVariant].into(),
            )),
            format!(
                "Not counted for **Classical League**: @_**alice** vs @_**bob** has the wrong time control and is the wrong variant. If this was a mistake, contact a moderator: {link}"
            ),
        ),
        (
            Outcome::Invalid(Breach::Decision(Decision::WhiteWon(Win::VictoryClaimed))),
            format!(
                "Not counted for **Classical League**: @_**alice** vs @_**bob** ended with a claimed victory, which is not permitted. If this was a mistake, contact a moderator: {link}"
            ),
        ),
        (
            Outcome::Invalid(Breach::Void(VoidReason::Aborted)),
            format!(
                "Not counted for **Classical League**: @_**alice** vs @_**bob** was aborted. If this was a mistake, contact a moderator: {link}"
            ),
        ),
        (
            Outcome::Declined(Refusal::ResultAlreadySet),
            format!(
                "Not counted for **Classical League**: the league already has a result for @_**alice** vs @_**bob**. If this game should count, contact a moderator: {link}"
            ),
        ),
        (
            Outcome::Failed,
            format!(
                "Not yet counted for **Classical League**: I couldn't report @_**alice** vs @_**bob** to the league. A moderator can enter it by hand: {link}"
            ),
        ),
    ] {
        assert_eq!(
            reported(Notice::Outcome(outcome.clone())),
            expected,
            "{outcome:?}"
        );
    }
}
