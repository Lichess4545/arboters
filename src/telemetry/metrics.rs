use metrics::{Unit, describe_histogram, histogram};
use reqwest::Response;
use tokio::time::Instant;

const REQUEST_DURATION: &str = "arboters_outbound_request_duration_seconds";
const TIMED_OUT: &str = "timeout";
const UNREACHABLE: &str = "unreachable";
const FAILED: &str = "failed";

pub fn describe() {
    describe_histogram!(
        REQUEST_DURATION,
        Unit::Seconds,
        "How long a request to an outside service took to answer, by service, endpoint, and status"
    );
}

pub async fn measured(
    service: &'static str,
    endpoint: &'static str,
    sending: impl Future<Output = reqwest::Result<Response>>,
) -> reqwest::Result<Response> {
    let started = Instant::now();
    let sent = sending.await;
    histogram!(
        REQUEST_DURATION,
        "service" => service,
        "endpoint" => endpoint,
        "status" => status_of(&sent),
    )
    .record(started.elapsed());
    sent
}

fn status_of(sent: &reqwest::Result<Response>) -> String {
    match sent {
        Ok(response) => response.status().as_str().to_owned(),
        Err(error) if error.is_timeout() => TIMED_OUT.to_owned(),
        Err(error) if error.is_connect() => UNREACHABLE.to_owned(),
        Err(_) => FAILED.to_owned(),
    }
}
