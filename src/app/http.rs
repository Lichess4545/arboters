mod config;
pub mod metrics;

use std::net::SocketAddr;

use axum::Router;
use axum::extract::{MatchedPath, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::Response;
use axum::routing::get;
use futures::future::try_join_all;
use metrics_exporter_prometheus::PrometheusHandle;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use crate::health::{Availability, Health};
pub use config::Config;

pub fn router(health: watch::Receiver<Option<Health>>, prometheus: PrometheusHandle) -> Router {
    Router::new()
        .route("/livez", get(liveness))
        .route("/readyz", get(readiness))
        .with_state(health)
        .route(
            "/metrics",
            get(move || std::future::ready(prometheus.render())),
        )
}

fn measured(router: Router) -> Router {
    router.layer(middleware::from_fn(measure))
}

pub async fn bind(address: SocketAddr) -> std::io::Result<TcpListener> {
    let listener = TcpListener::bind(address).await?;
    tracing::info!(address = %listener.local_addr()?, "http server listening");
    Ok(listener)
}

pub async fn serve(
    servers: impl IntoIterator<Item = (TcpListener, Router)>,
    shutdown: CancellationToken,
) -> std::io::Result<()> {
    try_join_all(servers.into_iter().map(|(listener, router)| {
        axum::serve(listener, measured(router))
            .with_graceful_shutdown(shutdown.clone().cancelled_owned())
            .into_future()
    }))
    .await?;
    Ok(())
}

async fn measure(route: Option<MatchedPath>, request: Request, next: Next) -> Response {
    let method = request.method().clone();
    let started = Instant::now();
    let response = next.run(request).await;
    metrics::request_answered(
        &method,
        route.as_ref(),
        response.status(),
        started.elapsed(),
    );
    response
}

async fn liveness() -> StatusCode {
    StatusCode::OK
}

async fn readiness(State(health): State<watch::Receiver<Option<Health>>>) -> StatusCode {
    if matches!(
        &*health.borrow(),
        Some(Health {
            postgres: Availability::Available(()),
            ..
        })
    ) {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}

#[cfg(test)]
mod tests;
