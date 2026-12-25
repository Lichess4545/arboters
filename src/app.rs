pub mod config;
mod database;
mod http;
mod prometheus;
pub mod telemetry;

use axum::Router;
use kameo::actor::{ActorRef, PreparedActor, Spawn};
use rand::SeedableRng;
use rand::rngs::StdRng;
use sqlx::PgPool;
use tokio::net::TcpListener;
use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{broadcast, watch};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::accounts::{
    self, LeagueName, LinkCommands, Linker, NamedLeague, OpenLeagues, PageLinks, Pages,
    PostgresAccounts, RuleCommands,
};
use crate::commands::{Commands, Listener, PostgresConfirmations};
use crate::game_monitor::recheck::Rechecker;
use crate::game_monitor::{
    GameEvent, GameMonitor, PostgresFixturesStore, PostgresPublishedEventsStore,
    PostgresRecheckStore, http_client, http_client_without_redirects,
};
use crate::health::{Health, HealthCheck};
use crate::heltour::{self, ActiveLeagues, Heltour};
use crate::league_channels::{LeagueChannelCommands, PostgresLeagueChannels};
use crate::league_games::{GameLinks, GameReport, Reporter};
use crate::lichess;
use crate::responses::{PostgresResponses, Responder, ResponseCommands, TopicFollower};
use crate::scheduling::Scheduler;
use crate::signups::{PostgresSignUps, Reactor};
use crate::status::{Shutdown, Signal, Status};
use crate::subscriptions::{Notifier, PostgresSubscriptions, SubscriptionCommands};
use crate::telemetry::cause_of;
use crate::zulip::{
    self, Inbox, ResponseBotSignIn, ZulipMessageReader, ZulipMessenger, ZulipResponseBots,
};
use config::Config;
use prometheus::Sampler;

pub async fn run(config: Config) -> anyhow::Result<()> {
    let prometheus = prometheus::install()?;
    let pool = database::connect(&config.database).await?;
    let sampler = Sampler::spawn(Sampler::new(prometheus.clone(), pool.clone()));
    let http = http_client()?;
    let messenger = ZulipMessenger::new(http.clone(), &config.zulip);
    let probes = http::bind(config.http.address()).await?;
    let pages = http::bind(config.accounts.address()).await?;
    let subscriptions = PostgresSubscriptions::new(pool.clone());
    let lichess_api = lichess_api(&config.lichess, &http)?;
    let heltour = Heltour::new(http.clone(), &config.heltour);
    let status = Status::new(messenger.clone(), config.status.clone())?;
    let lichess = &config.lichess.base_url;
    let active_leagues = watch::Sender::new(ActiveLeagues::default());
    let (subscription_commands, subscriptions_listener) =
        start_subscription_commands(&config, &subscriptions, &active_leagues);
    let (scheduler, scheduling_listener) = Scheduling::prepare();
    let (registering, registrations_listener) = Registering::start(&pool, &active_leagues);
    let (responding, responses_listener) = Responding::prepare(&config, &http, &pool);
    let (link_commands, link_listener) = start_link_commands(&config, &pool);
    let (ruling, rules_listener) = Ruling::start(&pool, &active_leagues);
    let (health_check, health) = start_health(&config, &http, &pool, heltour.clone(), &lichess_api);
    let status = Status::spawn((status, health.clone()));
    let conversations = Conversations::spawn(
        (&http, &messenger),
        &config,
        &pool,
        vec![
            subscriptions_listener,
            scheduling_listener,
            registrations_listener,
            responses_listener,
            link_listener,
            rules_listener,
        ],
    );
    let responding = Responding::start(responding, &conversations, &config, &messenger);
    let accounts = accounts::Linking::new(PostgresAccounts::new(pool.clone()), heltour.clone());
    let joins = (&heltour, &pool, &active_leagues);
    let linking = Linking::start(link_commands, &accounts, joins, &messenger, &conversations);
    let monitor = game_monitor(&config, &pool, &lichess_api, &status);
    let notifier = Notifier::new(subscriptions.clone(), messenger.clone(), lichess.clone());
    let reporter = reporter(&config, &heltour, &active_leagues);
    let news = (monitor.events(), reporter.as_ref().map(Reporter::reports));
    let subscribing = Subscribing::start(subscription_commands, notifier, news).await;
    let scheduling = Scheduling::start(
        scheduler,
        (&conversations, &subscribing),
        &pool,
        &heltour,
        &messenger,
        &active_leagues,
    )
    .await;
    let account_pages = linking.pages(&config, &pool, &accounts, &lichess_api, &active_leagues);
    let mut games = Games::start(
        (&config, &pool, &conversations),
        (heltour, lichess_api, active_leagues),
        (monitor, health.clone(), reporter),
    )
    .await;

    let mut http_server = HttpServer::start([
        (probes, http::router(health, prometheus)),
        (pages, account_pages),
    ]);

    let down: anyhow::Result<Signal> = tokio::select! {
        signal = shutdown_requested() => Ok(signal),
        error = http_server.stopped() => Err(error),
        () = status.wait_for_shutdown() => Err(anyhow::anyhow!("status stopped unexpectedly")),
        error = HealthCheck::stopped(&health_check) => Err(error),
        error = games.stopped() => Err(error),
        error = conversations.stopped() => Err(error),
        error = responding.stopped() => Err(error),
        error = subscribing.stopped() => Err(error),
        error = linking.stopped() => Err(error),
        error = registering.stopped() => Err(error),
        error = ruling.stopped() => Err(error),
        error = scheduling.stopped() => Err(error),
        () = sampler.wait_for_shutdown() => Err(anyhow::anyhow!("metrics sampler stopped unexpectedly")),
    };

    games.stop().await;
    linking.stop().await;
    conversations.stop().await;
    responding.stop().await;
    subscribing.stop().await;
    registering.stop().await;
    ruling.stop().await;
    scheduling.stop().await;
    stop(&health_check).await;
    stop(&sampler).await;
    post_shutdown(&status, &down).await;
    let http_exit = http_server.stop().await;

    exit_with(down, http_exit)
}

fn game_monitor(
    config: &Config,
    pool: &PgPool,
    lichess: &lichess::Api,
    status: &ActorRef<Status<ZulipMessenger>>,
) -> GameMonitor<PostgresFixturesStore, PostgresPublishedEventsStore> {
    GameMonitor::new(
        lichess.clone(),
        config.lichess.clone(),
        PostgresFixturesStore::new(pool.clone()),
        PostgresPublishedEventsStore::new(pool.clone()),
        status.clone().recipient(),
    )
}

fn reporter(
    config: &Config,
    heltour: &Heltour,
    active_leagues: &watch::Sender<ActiveLeagues>,
) -> Option<Reporter> {
    if !config.league_games.report {
        tracing::info!("reports to Heltour are off");
        return None;
    }
    Some(Reporter::new(
        heltour.clone(),
        config.lichess.base_url.clone(),
        active_leagues.subscribe(),
    ))
}

fn lichess_api(config: &lichess::Config, http: &reqwest::Client) -> reqwest::Result<lichess::Api> {
    Ok(lichess::Api::new(
        http.clone(),
        http_client_without_redirects()?,
        &config.base_url,
        config.token.clone(),
    ))
}

fn start_subscription_commands(
    config: &Config,
    subscriptions: &PostgresSubscriptions,
    active_leagues: &watch::Sender<ActiveLeagues>,
) -> (
    ActorRef<SubscriptionCommands<PostgresSubscriptions>>,
    Listener,
) {
    SubscriptionCommands::new(
        subscriptions.clone(),
        config.lichess.base_url.clone(),
        active_leagues.subscribe(),
    )
    .listen()
}

fn start_link_commands(
    config: &Config,
    pool: &PgPool,
) -> (
    (
        ActorRef<LinkCommands<PostgresAccounts>>,
        PageLinks<PostgresAccounts>,
    ),
    Listener,
) {
    let page_links = PageLinks::new(
        PostgresAccounts::new(pool.clone()),
        config.accounts.public_url.clone(),
        config.accounts.link_lifetime,
    );
    let (link_commands, listener) = LinkCommands::new(page_links.clone()).listen();
    ((link_commands, page_links), listener)
}

fn open_for_linking(active_leagues: watch::Receiver<ActiveLeagues>) -> OpenLeagues {
    OpenLeagues::new(move || {
        active_leagues
            .borrow()
            .leagues
            .iter()
            .filter_map(|league| {
                Some(NamedLeague {
                    league: league.tag.monitored(),
                    name: LeagueName::try_new(league.name.to_string()).ok()?,
                })
            })
            .collect()
    })
}

fn start_health(
    config: &Config,
    http: &reqwest::Client,
    pool: &PgPool,
    heltour: Heltour,
    lichess: &lichess::Api,
) -> (ActorRef<HealthCheck>, watch::Receiver<Option<Health>>) {
    let health_check = HealthCheck::new(
        config.health,
        pool.clone(),
        heltour,
        config.lichess.token.is_some().then(|| lichess.clone()),
        zulip::Api::new(http.clone(), &config.zulip),
    );
    let health = health_check.health();
    (HealthCheck::spawn(health_check), health)
}

struct Games {
    monitor: ActorRef<GameMonitor<PostgresFixturesStore, PostgresPublishedEventsStore>>,
    reporter: Option<ActorRef<Reporter>>,
    game_links: ActorRef<GameLinks<PostgresLeagueChannels>>,
    sync: JoinHandle<()>,
    rechecker: ActorRef<Rechecker<PostgresRecheckStore>>,
}

impl Games {
    async fn start(
        (config, pool, conversations): (&Config, &PgPool, &Conversations),
        (heltour, lichess, active_leagues): (Heltour, lichess::Api, watch::Sender<ActiveLeagues>),
        (monitor, health, reporter): (
            GameMonitor<PostgresFixturesStore, PostgresPublishedEventsStore>,
            watch::Receiver<Option<Health>>,
            Option<Reporter>,
        ),
    ) -> Self {
        let reporter = reporter.map(|reporter| Reporter::spawn((reporter, monitor.events())));
        if let Some(reporter) = &reporter {
            reporter.wait_for_startup().await;
        }
        let active_fixtures = monitor.active_fixtures();
        let monitor = GameMonitor::spawn((monitor, health));
        monitor.wait_for_startup().await;
        let game_links = GameLinks::spawn((
            GameLinks::new(
                PostgresLeagueChannels::new(pool.clone()),
                lichess.clone(),
                config.lichess.base_url.clone(),
                monitor.clone().recipient(),
                reporter.clone().map(ActorRef::recipient),
            ),
            conversations.inbox.clone().recipient(),
        ));
        #[expect(
            clippy::disallowed_methods,
            reason = "known deviation, long-running work in tasks, not actors: `app` watches their handles, so a stop still ends the process: agents/architecture/known-deviations.md"
        )]
        let sync = tokio::spawn(heltour::sync::keep_in_sync(
            heltour,
            monitor.clone().recipient(),
            active_leagues,
            config.heltour_sync.refresh_interval,
        ));
        let rechecker = Rechecker::spawn(Rechecker::new(
            lichess,
            PostgresRecheckStore::new(pool.clone()),
            active_fixtures,
            monitor.clone().recipient(),
            config.game_recheck,
        ));
        Self {
            monitor,
            reporter,
            game_links,
            sync,
            rechecker,
        }
    }

    async fn stopped(&mut self) -> anyhow::Error {
        tokio::select! {
            () = self.monitor.wait_for_shutdown() => anyhow::anyhow!("game monitor stopped unexpectedly"),
            error = reporter_stopped(self.reporter.as_ref()) => error,
            () = self.game_links.wait_for_shutdown() => anyhow::anyhow!("game links stopped unexpectedly"),
            exit = &mut self.sync => match exit {
                Ok(()) => anyhow::anyhow!("heltour sync stopped unexpectedly"),
                Err(error) => error.into(),
            },
            () = self.rechecker.wait_for_shutdown() => anyhow::anyhow!("finished games recheck stopped unexpectedly"),
        }
    }

    async fn stop(&self) {
        self.sync.abort();
        stop(&self.rechecker).await;
        stop(&self.game_links).await;
        stop(&self.monitor).await;
        if let Some(reporter) = &self.reporter {
            stop(reporter).await;
        }
    }
}

async fn reporter_stopped(reporter: Option<&ActorRef<Reporter>>) -> anyhow::Error {
    let Some(reporter) = reporter else {
        return std::future::pending().await;
    };
    reporter.wait_for_shutdown().await;
    anyhow::anyhow!("Heltour reporter stopped unexpectedly")
}

async fn post_shutdown(status: &ActorRef<Status<ZulipMessenger>>, down: &anyhow::Result<Signal>) {
    let shutdown = match down {
        Ok(signal) => Shutdown::Requested(*signal),
        Err(error) => Shutdown::Failed(format!("{error:#}")),
    };
    if status.ask(shutdown).await.is_err() {
        tracing::warn!("status is not running; shutdown not posted");
    }
    stop(status).await;
}

fn exit_with(down: anyhow::Result<Signal>, http_exit: anyhow::Result<()>) -> anyhow::Result<()> {
    match down {
        Ok(_) => {
            http_exit?;
            tracing::info!("shutdown complete");
            Ok(())
        }
        Err(error) => {
            if let Err(http_error) = http_exit {
                tracing::warn!(error = %http_error, error.cause = cause_of(&*http_error), "http server failed while shutting down");
            }
            tracing::error!(error = %error, error.cause = cause_of(&*error), "arboters stopped");
            Err(error)
        }
    }
}

struct Conversations {
    commands: ActorRef<Commands<PostgresConfirmations>>,
    inbox: ActorRef<Inbox>,
}

impl Conversations {
    fn spawn(
        (http, messenger): (&reqwest::Client, &ZulipMessenger),
        config: &Config,
        pool: &PgPool,
        listeners: Vec<Listener>,
    ) -> Self {
        let commands = Commands::spawn(Commands::new(
            listeners,
            PostgresConfirmations::new(pool.clone()),
            config.commands.confirmation_lifetime,
        ));
        let inbox = Inbox::spawn(Inbox::new(
            http.clone(),
            &config.zulip,
            messenger.clone(),
            commands.clone().reply_recipient(),
            commands.clone().recipient(),
            commands.clone().reply_recipient(),
        ));
        Self { commands, inbox }
    }

    async fn stopped(&self) -> anyhow::Error {
        tokio::select! {
            () = self.commands.wait_for_shutdown() => anyhow::anyhow!("commands stopped unexpectedly"),
            () = self.inbox.wait_for_shutdown() => anyhow::anyhow!("zulip inbox stopped unexpectedly"),
        }
    }

    async fn stop(&self) {
        stop(&self.inbox).await;
        stop(&self.commands).await;
    }
}

struct HttpServer {
    stopped: CancellationToken,
    serving: Option<JoinHandle<std::io::Result<()>>>,
}

impl HttpServer {
    fn start(servers: [(TcpListener, Router); 2]) -> Self {
        let stopped = CancellationToken::new();
        #[expect(
            clippy::disallowed_methods,
            reason = "known deviation, long-running work in tasks, not actors: `app` watches their handles, so a stop still ends the process: agents/architecture/known-deviations.md"
        )]
        let serving = tokio::spawn(http::serve(servers, stopped.clone()));
        Self {
            stopped,
            serving: Some(serving),
        }
    }

    async fn stopped(&mut self) -> anyhow::Error {
        let Some(serving) = &mut self.serving else {
            return std::future::pending().await;
        };
        let exit = serving.await;
        self.serving = None;
        match exit {
            Ok(Ok(())) => anyhow::anyhow!("http server stopped unexpectedly"),
            Ok(Err(error)) => error.into(),
            Err(error) => error.into(),
        }
    }

    async fn stop(self) -> anyhow::Result<()> {
        self.stopped.cancel();
        let Some(serving) = self.serving else {
            return Ok(());
        };
        Ok(serving.await??)
    }
}

struct Registering {
    commands: ActorRef<LeagueChannelCommands<PostgresLeagueChannels>>,
}

impl Registering {
    fn start(pool: &PgPool, active_leagues: &watch::Sender<ActiveLeagues>) -> (Self, Listener) {
        let (commands, listener) = LeagueChannelCommands::new(
            PostgresLeagueChannels::new(pool.clone()),
            active_leagues.subscribe(),
        )
        .listen();
        (Self { commands }, listener)
    }

    async fn stopped(&self) -> anyhow::Error {
        self.commands.wait_for_shutdown().await;
        anyhow::anyhow!("league channel commands stopped unexpectedly")
    }

    async fn stop(&self) {
        stop(&self.commands).await;
    }
}

struct Ruling {
    commands: ActorRef<RuleCommands<PostgresAccounts>>,
}

impl Ruling {
    fn start(pool: &PgPool, active_leagues: &watch::Sender<ActiveLeagues>) -> (Self, Listener) {
        let (commands, listener) = RuleCommands::new(
            PostgresAccounts::new(pool.clone()),
            active_leagues.subscribe(),
        )
        .listen();
        (Self { commands }, listener)
    }

    async fn stopped(&self) -> anyhow::Error {
        self.commands.wait_for_shutdown().await;
        anyhow::anyhow!("league rule commands stopped unexpectedly")
    }

    async fn stop(&self) {
        stop(&self.commands).await;
    }
}

struct Scheduling {
    scheduler:
        ActorRef<Scheduler<PostgresLeagueChannels, Heltour, PostgresAccounts, ZulipMessenger>>,
}

impl Scheduling {
    fn prepare() -> (
        PreparedActor<Scheduler<PostgresLeagueChannels, Heltour, PostgresAccounts, ZulipMessenger>>,
        Listener,
    ) {
        let scheduler = Scheduler::prepare();
        let listener = Scheduler::listener(scheduler.actor_ref().clone());
        (scheduler, listener)
    }

    async fn start(
        prepared: PreparedActor<
            Scheduler<PostgresLeagueChannels, Heltour, PostgresAccounts, ZulipMessenger>,
        >,
        (conversations, subscribing): (&Conversations, &Subscribing),
        pool: &PgPool,
        heltour: &Heltour,
        messenger: &ZulipMessenger,
        active_leagues: &watch::Sender<ActiveLeagues>,
    ) -> Self {
        let scheduler = prepared.actor_ref().clone();
        prepared.spawn((
            Scheduler::new(
                PostgresLeagueChannels::new(pool.clone()),
                heltour.clone(),
                PostgresAccounts::new(pool.clone()),
                messenger.clone(),
                active_leagues.subscribe(),
                subscribing.notifier.clone().recipient(),
            ),
            conversations.inbox.clone().recipient(),
        ));
        scheduler.wait_for_startup().await;
        Self { scheduler }
    }

    async fn stopped(&self) -> anyhow::Error {
        self.scheduler.wait_for_shutdown().await;
        anyhow::anyhow!("scheduler stopped unexpectedly")
    }

    async fn stop(&self) {
        stop(&self.scheduler).await;
    }
}

type ResponseCommandsActor =
    ResponseCommands<PostgresResponses, ZulipMessageReader, ZulipResponseBots>;

struct Responding {
    commands: ActorRef<ResponseCommandsActor>,
    sign_in: ActorRef<ResponseBotSignIn>,
    responder: ActorRef<
        Responder<PostgresResponses, ZulipMessenger, ZulipResponseBots, ZulipMessageReader>,
    >,
    follower: ActorRef<TopicFollower<PostgresResponses, ZulipMessenger, ZulipMessageReader>>,
}

struct PreparedResponding {
    commands: ActorRef<ResponseCommandsActor>,
    sign_in: ActorRef<ResponseBotSignIn>,
    responses: PostgresResponses,
    chat: ZulipMessageReader,
    bots: ZulipResponseBots,
}

impl Responding {
    fn prepare(
        config: &Config,
        http: &reqwest::Client,
        pool: &PgPool,
    ) -> (PreparedResponding, Listener) {
        let responses = PostgresResponses::new(pool.clone());
        let chat =
            ZulipMessageReader::new(http.clone(), &config.zulip).ignoring(&config.response_bots);
        let (bots, sign_in) =
            ZulipResponseBots::new(http.clone(), &config.zulip, &config.response_bots);
        let (commands, listener) = ResponseCommands::new(
            responses.clone(),
            chat.clone(),
            bots.clone(),
            config.zulip.site.clone(),
            &config.responses,
        )
        .listen();
        let prepared = PreparedResponding {
            commands,
            sign_in: ResponseBotSignIn::spawn(sign_in),
            responses,
            chat,
            bots,
        };
        (prepared, listener)
    }

    fn start(
        prepared: PreparedResponding,
        conversations: &Conversations,
        config: &Config,
        messenger: &ZulipMessenger,
    ) -> Self {
        let PreparedResponding {
            commands,
            sign_in,
            responses,
            chat,
            bots,
        } = prepared;
        let follower = TopicFollower::spawn((
            TopicFollower::new(
                responses.clone(),
                messenger.clone(),
                chat.clone(),
                config.zulip.site.clone(),
                &config.responses,
            ),
            conversations.inbox.clone().recipient(),
        ));
        let responder = Responder::spawn((
            Responder::new(
                responses,
                messenger.clone(),
                bots,
                chat,
                config.zulip.site.clone(),
                &config.responses,
                StdRng::from_os_rng(),
            ),
            conversations.inbox.clone().recipient(),
        ));
        Self {
            commands,
            sign_in,
            responder,
            follower,
        }
    }

    async fn stopped(&self) -> anyhow::Error {
        tokio::select! {
            () = self.commands.wait_for_shutdown() => anyhow::anyhow!("response commands stopped unexpectedly"),
            () = self.responder.wait_for_shutdown() => anyhow::anyhow!("responder stopped unexpectedly"),
            () = self.follower.wait_for_shutdown() => anyhow::anyhow!("topic follower stopped unexpectedly"),
            () = self.sign_in.wait_for_shutdown() => anyhow::anyhow!("response bot sign-in stopped unexpectedly"),
        }
    }

    async fn stop(&self) {
        stop(&self.responder).await;
        stop(&self.follower).await;
        stop(&self.sign_in).await;
        stop(&self.commands).await;
    }
}

struct Linking {
    commands: ActorRef<LinkCommands<PostgresAccounts>>,
    linker: ActorRef<Linker<PostgresAccounts, Heltour, Heltour, ZulipMessenger>>,
    reactor: ActorRef<Reactor<PostgresSignUps, ZulipMessenger>>,
}

impl Linking {
    fn start(
        (commands, links): (
            ActorRef<LinkCommands<PostgresAccounts>>,
            PageLinks<PostgresAccounts>,
        ),
        linking: &accounts::Linking<PostgresAccounts, Heltour>,
        (heltour, pool, active_leagues): (&Heltour, &PgPool, &watch::Sender<ActiveLeagues>),
        messenger: &ZulipMessenger,
        conversations: &Conversations,
    ) -> Self {
        let reactor = Reactor::spawn((
            Reactor::new(PostgresSignUps::new(pool.clone()), messenger.clone()),
            conversations.inbox.clone().recipient(),
        ));
        let linker = Linker::spawn((
            Linker::new(
                linking.clone(),
                links,
                heltour.clone(),
                open_for_linking(active_leagues.subscribe()),
                messenger.clone(),
                reactor.clone().recipient(),
            ),
            conversations.inbox.clone().recipient(),
        ));
        let filling = linking.clone();
        #[expect(
            clippy::disallowed_methods,
            reason = "known deviation, detached timer tasks: `app` also starts `Linking::fill_league_site` with a `tokio::spawn` whose handle it drops: agents/architecture/known-deviations.md"
        )]
        tokio::spawn(async move { filling.fill_league_site().await });
        Self {
            commands,
            linker,
            reactor,
        }
    }

    fn pages(
        &self,
        config: &Config,
        pool: &PgPool,
        linking: &accounts::Linking<PostgresAccounts, Heltour>,
        lichess: &lichess::Api,
        active_leagues: &watch::Sender<ActiveLeagues>,
    ) -> Router {
        Pages::new(
            PostgresAccounts::new(pool.clone()),
            linking.clone(),
            lichess.clone(),
            &config.accounts,
            open_for_linking(active_leagues.subscribe()),
            self.reactor.clone().recipient(),
        )
        .router()
    }

    async fn stopped(&self) -> anyhow::Error {
        tokio::select! {
            () = self.commands.wait_for_shutdown() => anyhow::anyhow!("link commands stopped unexpectedly"),
            () = self.linker.wait_for_shutdown() => anyhow::anyhow!("linker stopped unexpectedly"),
            () = self.reactor.wait_for_shutdown() => anyhow::anyhow!("sign-up reactor stopped unexpectedly"),
        }
    }

    async fn stop(&self) {
        stop(&self.linker).await;
        stop(&self.reactor).await;
        stop(&self.commands).await;
    }
}

struct Subscribing {
    commands: ActorRef<SubscriptionCommands<PostgresSubscriptions>>,
    notifier: ActorRef<Notifier<PostgresSubscriptions, ZulipMessenger>>,
}

impl Subscribing {
    async fn start(
        commands: ActorRef<SubscriptionCommands<PostgresSubscriptions>>,
        notifier: Notifier<PostgresSubscriptions, ZulipMessenger>,
        (events, reports): (
            broadcast::Receiver<GameEvent>,
            Option<broadcast::Receiver<GameReport>>,
        ),
    ) -> Self {
        let notifier = Notifier::spawn((notifier, events, reports));
        notifier.wait_for_startup().await;
        Self { commands, notifier }
    }

    async fn stopped(&self) -> anyhow::Error {
        tokio::select! {
            () = self.commands.wait_for_shutdown() => anyhow::anyhow!("subscription commands stopped unexpectedly"),
            () = self.notifier.wait_for_shutdown() => anyhow::anyhow!("notifier stopped unexpectedly"),
        }
    }

    async fn stop(&self) {
        stop(&self.notifier).await;
        stop(&self.commands).await;
    }
}

async fn stop<A: kameo::Actor>(actor: &ActorRef<A>) {
    if actor.stop_gracefully().await.is_ok() {
        actor.wait_for_shutdown().await;
    }
}

async fn shutdown_requested() -> Signal {
    let terminate = async {
        match signal(SignalKind::terminate()) {
            Ok(mut terminations) => {
                terminations.recv().await;
            }
            Err(error) => {
                tracing::warn!(error = %error, error.cause = cause_of(&error), "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    let received = tokio::select! {
        _ = tokio::signal::ctrl_c() => Signal::Interrupt,
        () = terminate => Signal::Terminate,
    };
    tracing::info!(signal = %received, "shutdown requested");
    received
}
