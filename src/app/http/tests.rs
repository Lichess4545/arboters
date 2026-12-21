use axum::body::{Body, to_bytes};
use axum::http::Request;
use metrics_exporter_prometheus::PrometheusBuilder;
use tower::ServiceExt;

use super::*;
use crate::health::{Recovery, Unavailable};

fn postgres(postgres: Availability) -> Health {
    Health {
        postgres,
        heltour: Availability::Available(()),
        lichess: None,
        zulip: Availability::Available(()),
    }
}

fn postgres_unavailable() -> Health {
    postgres(Availability::Unavailable(Unavailable {
        recovery: Recovery::Recoverable,
        error: "connection refused".to_owned(),
    }))
}

fn probes(health: Option<Health>) -> Router {
    let prometheus = PrometheusBuilder::new().build_recorder().handle();
    router(watch::channel(health).1, prometheus)
}

async fn status(health: Option<Health>, path: &str) -> StatusCode {
    answer(&probes(health), path).await.0
}

async fn answer(router: &Router, path: &str) -> (StatusCode, String) {
    let request = Request::get(path).body(Body::empty()).unwrap();
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

async fn scraped_after(prometheus: PrometheusHandle, path: &str) -> (StatusCode, String) {
    let probes = measured(router(watch::channel(None).1, prometheus));
    answer(&probes, path).await;
    answer(&probes, "/metrics").await
}

fn counted_routes(scraped: &str) -> Vec<&str> {
    scraped
        .lines()
        .filter(|line| line.starts_with("arboters_http_request_duration_seconds_count{"))
        .filter_map(|line| line.split("route=\"").nth(1)?.split('"').next())
        .collect()
}

#[tokio::test]
async fn livez_answers_200_while_the_database_is_not_ready() {
    assert_eq!(
        status(Some(postgres_unavailable()), "/livez").await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn readyz_answers_200_once_health_finds_the_database_ready() {
    assert_eq!(
        status(Some(postgres(Availability::Available(()))), "/readyz").await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn readyz_answers_503_before_health_has_checked() {
    assert_eq!(
        status(None, "/readyz").await,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn readyz_answers_503_while_health_does_not_find_the_database_ready() {
    assert_eq!(
        status(Some(postgres_unavailable()), "/readyz").await,
        StatusCode::SERVICE_UNAVAILABLE
    );
}

#[tokio::test]
async fn metrics_answers_200_with_the_requests_answered_by_route() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let _recording = ::metrics::set_default_local_recorder(&recorder);
    let (status, scraped) = scraped_after(recorder.handle(), "/livez").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(counted_routes(&scraped), ["/livez"]);
}

#[tokio::test]
async fn metrics_counts_a_request_no_route_matches_without_its_path() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let _recording = ::metrics::set_default_local_recorder(&recorder);
    let (_, scraped) = scraped_after(recorder.handle(), "/accounts/12345").await;
    assert_eq!(counted_routes(&scraped), ["unmatched"]);
}
