mod config;

use std::net::SocketAddr;

use axum::Router;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use futures::future::try_join_all;
use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

use crate::health::{Availability, Health};
pub use config::Config;

pub fn router(health: watch::Receiver<Option<Health>>) -> Router {
    Router::new()
        .route("/livez", get(liveness))
        .route("/readyz", get(readiness))
        .with_state(health)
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
        axum::serve(listener, router)
            .with_graceful_shutdown(shutdown.clone().cancelled_owned())
            .into_future()
    }))
    .await?;
    Ok(())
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
