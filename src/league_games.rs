mod config;
mod game_links;
pub mod metrics;

use std::collections::{BTreeSet, HashSet};
use std::convert::Infallible;
use std::time::Duration;

use futures::Stream;
use kameo::Actor;
use kameo::actor::ActorRef;
use kameo::message::{Context, Message, StreamMessage};
use time::OffsetDateTime;
use tokio::sync::{broadcast, watch};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use tokio_stream::wrappers::errors::BroadcastStreamRecvError;
use url::Url;

use crate::game_monitor::{
    self, Decision, Difference, Draw, Fixture, GameChange, GameEvent, GameEventKind, League,
    MatchedFixture, VoidReason, Win,
};
use crate::heltour::{
    ActiveLeagues, Heltour, PairingResult, PairingUpdate, Refusal, UpdatePairingError, league,
};
use crate::lichess::{Game, GameId};
use crate::telemetry::{actor_name, cause_of};

pub use config::Config;
pub use game_links::{GameLinks, InboxUnavailable};

const REPORTS_CAPACITY: usize = 256;
const SCHEDULED_TIME_TIMEOUT: Duration = Duration::from_secs(30);
const NEAR_THE_SCHEDULED_TIME: time::Duration = time::Duration::hours(2);

#[derive(Debug)]
pub struct Reporter {
    heltour: Heltour,
    lichess: Url,
    active_leagues: watch::Receiver<ActiveLeagues>,
    reports: broadcast::Sender<GameReport>,
    asked: HashSet<GameId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameAsked(pub GameId);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Breach {
    Terms(BTreeSet<Difference>),
    Decision(Decision),
    Void(VoidReason),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Reported(Option<PairingResult>),
    Invalid(Breach),
    Declined(Refusal),
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    Warning(BTreeSet<Difference>),
    Outcome(Outcome),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameReport {
    pub game: Game,
    pub league: League,
    pub league_name: league::Name,
    pub notice: Notice,
}

impl Reporter {
    #[must_use]
    pub fn new(
        heltour: Heltour,
        lichess: Url,
        active_leagues: watch::Receiver<ActiveLeagues>,
    ) -> Self {
        Self {
            heltour,
            lichess,
            active_leagues,
            reports: broadcast::Sender::new(REPORTS_CAPACITY),
            asked: HashSet::new(),
        }
    }

    #[must_use]
    pub fn reports(&self) -> broadcast::Receiver<GameReport> {
        self.reports.subscribe()
    }

    async fn report(&mut self, event: &GameEvent) {
        let asked = self.was_asked_about(event);
        for matched in &event.matched {
            let Some(league) = league::Tag::of_monitored(&matched.league) else {
                continue;
            };
            let outcome = self.report_to(&league, matched, event).await;
            let (Some(notice), Some(league_name)) = (
                self.notice(&league, matched, event, (outcome, asked)).await,
                self.name_of(&league),
            ) else {
                continue;
            };
            self.publish(GameReport {
                game: event.game().clone(),
                league: matched.league.clone(),
                league_name,
                notice,
            });
        }
    }

    async fn notice(
        &self,
        league: &league::Tag,
        matched: &MatchedFixture,
        event: &GameEvent,
        (outcome, asked): (Outcome, bool),
    ) -> Option<Notice> {
        let notice = notice_of(event.kind(), outcome)?;
        if asked || !breaks_settings(&notice) {
            return Some(notice);
        }
        let scheduled = self
            .scheduled_time(league, &matched.league, event.game())
            .await;
        let played = event
            .game()
            .created_at
            .unwrap_or_else(OffsetDateTime::now_utc);
        near(scheduled, played).then_some(notice)
    }

    fn was_asked_about(&mut self, event: &GameEvent) -> bool {
        let id = &event.game().id;
        match event.kind() {
            GameEventKind::GameStarted => self.asked.contains(id),
            GameEventKind::GameFinished => self.asked.remove(id),
        }
    }

    async fn scheduled_time(
        &self,
        league: &league::Tag,
        monitored: &League,
        game: &Game,
    ) -> Option<OffsetDateTime> {
        self.heltour
            .scheduled_time(league, game.user_ids(), SCHEDULED_TIME_TIMEOUT)
            .await
            .inspect_err(|error| {
                tracing::warn!(error = %error, error.cause = cause_of(error), game_id = %game.id, league_source = %monitored.source, league_key = %monitored.key, "could not read when the pairing is scheduled");
            })
            .ok()
            .flatten()
    }

    fn name_of(&self, league: &league::Tag) -> Option<league::Name> {
        self.active_leagues
            .borrow()
            .leagues
            .iter()
            .find(|active| active.tag == *league)
            .map(|active| active.name.clone())
            .or_else(|| league::Name::try_new(league.as_str()).ok())
    }

    async fn report_to(
        &self,
        league: &league::Tag,
        matched: &MatchedFixture,
        event: &GameEvent,
    ) -> Outcome {
        let game = event.game();
        let result = match judge(&event.change, &matched.fixture) {
            Ok(result) => result,
            Err(breach) => {
                metrics::invalid(&matched.league);
                tracing::info!(game_id = %game.id, league_source = %matched.league.source, league_key = %matched.league.key, ?breach, "game not reported to heltour");
                return Outcome::Invalid(breach);
            }
        };
        let update = PairingUpdate {
            league: league.clone(),
            white: game.white.user_id.clone(),
            black: game.black.user_id.clone(),
            game_link: game.id.link(&self.lichess),
            result,
        };
        match self.heltour.update_pairing(&update).await {
            Ok(()) => {
                metrics::reported(&matched.league);
                tracing::info!(game_id = %game.id, league_source = %matched.league.source, league_key = %matched.league.key, pairing_result = result.map(debug), "game reported to heltour");
                Outcome::Reported(result)
            }
            Err(UpdatePairingError::Refused(refusal)) => {
                metrics::declined(&matched.league);
                tracing::info!(game_id = %game.id, league_source = %matched.league.source, league_key = %matched.league.key, ?refusal, "heltour declined the game");
                Outcome::Declined(refusal)
            }
            Err(error) => {
                metrics::report_failed(&matched.league);
                tracing::warn!(error = %error, error.cause = cause_of(&error), game_id = %game.id, league_source = %matched.league.source, league_key = %matched.league.key, "could not report the game to heltour");
                Outcome::Failed
            }
        }
    }

    fn publish(&self, report: GameReport) {
        if self.reports.send(report).is_err() {
            tracing::debug!("no one follows the game reports");
        }
    }
}

pub fn report_stream(
    reports: broadcast::Receiver<GameReport>,
) -> impl Stream<Item = GameReport> + Send + Unpin + 'static {
    BroadcastStream::new(reports).filter_map(|received| match received {
        Ok(report) => Some(report),
        Err(BroadcastStreamRecvError::Lagged(skipped)) => {
            tracing::warn!(skipped, "fell behind the game reports; skipped some");
            None
        }
    })
}

fn notice_of(kind: GameEventKind, outcome: Outcome) -> Option<Notice> {
    match (kind, outcome) {
        (GameEventKind::GameStarted, Outcome::Invalid(Breach::Terms(differences))) => {
            Some(Notice::Warning(differences))
        }
        (GameEventKind::GameStarted, _) => None,
        (GameEventKind::GameFinished, outcome) => Some(Notice::Outcome(outcome)),
    }
}

const fn breaks_settings(notice: &Notice) -> bool {
    matches!(
        notice,
        Notice::Warning(_) | Notice::Outcome(Outcome::Invalid(Breach::Terms(_)))
    )
}

fn near(scheduled: Option<OffsetDateTime>, played: OffsetDateTime) -> bool {
    scheduled.is_some_and(|scheduled| (played - scheduled).abs() < NEAR_THE_SCHEDULED_TIME)
}

fn judge(change: &GameChange, fixture: &Fixture) -> Result<Option<PairingResult>, Breach> {
    let broken = broken_terms(fixture, change);
    if !broken.is_empty() {
        return Err(Breach::Terms(broken));
    }
    match change {
        GameChange::Started(_) => Ok(None),
        GameChange::Decided { decision, .. } => result_of(*decision)
            .map(Some)
            .ok_or(Breach::Decision(*decision)),
        GameChange::Void { reason, .. } => Err(Breach::Void(*reason)),
    }
}

fn broken_terms(fixture: &Fixture, change: &GameChange) -> BTreeSet<Difference> {
    let mut differences = fixture.differences_from(change.game());
    differences.remove(&Difference::ColorsFlipped);
    differences
}

const fn result_of(decision: Decision) -> Option<PairingResult> {
    match decision {
        Decision::WhiteWon(win) if counts(win) => Some(PairingResult::WhiteWon),
        Decision::BlackWon(win) if counts(win) => Some(PairingResult::BlackWon),
        Decision::Drawn(draw) if counts_as_draw(draw) => Some(PairingResult::Draw),
        Decision::WhiteWon(_) | Decision::BlackWon(_) | Decision::Drawn(_) => None,
    }
}

const fn counts(win: Win) -> bool {
    match win {
        Win::Checkmate | Win::Resignation | Win::OutOfTime | Win::VariantEnd => true,
        Win::VictoryClaimed | Win::CheatDetected | Win::Unknown => false,
    }
}

const fn counts_as_draw(draw: Draw) -> bool {
    match draw {
        Draw::AgreementOrRule
        | Draw::Stalemate
        | Draw::InsufficientMaterialClaimed
        | Draw::OutOfTime => true,
        Draw::PlayerLeft | Draw::Unknown => false,
    }
}

impl Actor for Reporter {
    type Args = (Self, broadcast::Receiver<GameEvent>);
    type Error = Infallible;

    fn name() -> &'static str {
        actor_name::<Self>()
    }

    fn on_start(
        (reporter, events): Self::Args,
        actor_ref: ActorRef<Self>,
    ) -> impl Future<Output = Result<Self, Self::Error>> + Send {
        actor_ref.attach_stream(game_monitor::event_stream(events), (), ());
        std::future::ready(Ok(reporter))
    }
}

impl Message<GameAsked> for Reporter {
    type Reply = ();

    fn handle(
        &mut self,
        GameAsked(game): GameAsked,
        _: &mut Context<Self, Self::Reply>,
    ) -> impl Future<Output = Self::Reply> + Send {
        self.asked.insert(game);
        std::future::ready(())
    }
}

impl Message<StreamMessage<GameEvent, (), ()>> for Reporter {
    type Reply = ();

    async fn handle(
        &mut self,
        message: StreamMessage<GameEvent, (), ()>,
        _: &mut Context<Self, Self::Reply>,
    ) {
        if let StreamMessage::Next(event) = message {
            self.report(&event).await;
        }
    }
}

#[cfg(test)]
mod tests;
