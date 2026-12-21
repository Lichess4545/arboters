use std::time::Duration;

use axum::extract::MatchedPath;
use axum::http::{Method, StatusCode};
use metrics::{Unit, describe_histogram, histogram};

const REQUEST_DURATION: &str = "arboters_http_request_duration_seconds";
const UNMATCHED_ROUTE: &str = "unmatched";
const OTHER_METHOD: &str = "other";
const STANDARD_METHODS: [Method; 9] = [
    Method::GET,
    Method::HEAD,
    Method::POST,
    Method::PUT,
    Method::DELETE,
    Method::CONNECT,
    Method::OPTIONS,
    Method::TRACE,
    Method::PATCH,
];

pub fn describe() {
    describe_histogram!(
        REQUEST_DURATION,
        Unit::Seconds,
        "How long the HTTP server took to answer, by method, route, and status"
    );
}

pub(super) fn request_answered(
    method: &Method,
    route: Option<&MatchedPath>,
    status: StatusCode,
    took: Duration,
) {
    histogram!(
        REQUEST_DURATION,
        "method" => method_label(method),
        "route" => route.map_or(UNMATCHED_ROUTE, MatchedPath::as_str).to_owned(),
        "status" => status.as_str().to_owned(),
    )
    .record(took);
}

fn method_label(method: &Method) -> String {
    if STANDARD_METHODS.contains(method) {
        method.as_str().to_owned()
    } else {
        OTHER_METHOD.to_owned()
    }
}
