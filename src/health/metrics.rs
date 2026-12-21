use std::time::Duration;

use metrics::{Unit, describe_gauge, describe_histogram, gauge, histogram};

use super::Availability;

const AVAILABLE: &str = "arboters_service_available";
const CHECK_DURATION: &str = "arboters_health_check_duration_seconds";

pub fn describe() {
    describe_gauge!(
        AVAILABLE,
        "1 while the last health check found the service available, 0 otherwise"
    );
    describe_histogram!(
        CHECK_DURATION,
        Unit::Seconds,
        "How long a service's health check took, retries included"
    );
}

pub(super) fn checked<T>(service: &'static str, availability: &Availability<T>, took: Duration) {
    let available = matches!(availability, Availability::Available(_));
    gauge!(AVAILABLE, "service" => service).set(u8::from(available));
    histogram!(CHECK_DURATION, "service" => service).record(took);
}
