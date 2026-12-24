use metrics::{Unit, counter, describe_counter};

const RESPONSES: &str = "arboters_responses_total";

pub fn describe() {
    describe_counter!(
        RESPONSES,
        Unit::Count,
        "Phrases overheard that have a response, by whether the response was posted, cooling down, unreadable, without a signed-in bot, or failed to post"
    );
}

pub(super) fn posted() {
    response("posted");
}

pub(super) fn cooling_down() {
    response("cooling_down");
}

pub(super) fn unreadable() {
    response("unreadable");
}

pub(super) fn without_bot() {
    response("without_bot");
}

pub(super) fn failed() {
    response("failed");
}

fn response(outcome: &'static str) {
    counter!(RESPONSES, "outcome" => outcome).increment(1);
}
