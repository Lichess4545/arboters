use metrics::{Unit, counter, describe_counter};

const PAIRING_UPDATE_RETRIES: &str = "arboters_heltour_pairing_update_retries_total";

pub fn describe() {
    describe_counter!(
        PAIRING_UPDATE_RETRIES,
        Unit::Count,
        "Pairing updates sent to heltour again after a failure that may pass on its own"
    );
}

pub(super) fn pairing_update_retried() {
    counter!(PAIRING_UPDATE_RETRIES).increment(1);
}
