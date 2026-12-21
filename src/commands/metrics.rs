use std::time::Duration;

use metrics::{Unit, counter, describe_counter, describe_histogram, histogram};

use crate::chat::Proposer;

const COMMAND_DURATION: &str = "arboters_command_duration_seconds";
const PROPOSALS: &str = "arboters_proposals_total";

pub fn describe() {
    describe_histogram!(
        COMMAND_DURATION,
        Unit::Seconds,
        "How long a message addressed to the bot took to answer, by whether a domain answered it, help was sent, or no command was recognized"
    );
    describe_counter!(
        PROPOSALS,
        Unit::Count,
        "Proposals that wait for their sender's confirmation, by the domain that proposed them and whether they were proposed or confirmed"
    );
}

pub(super) fn answered(took: Duration) {
    command(took, "answered");
}

pub(super) fn help_sent(took: Duration) {
    command(took, "help");
}

pub(super) fn unrecognized(took: Duration) {
    command(took, "unrecognized");
}

fn command(took: Duration, outcome: &'static str) {
    histogram!(COMMAND_DURATION, "outcome" => outcome).record(took);
}

pub(super) fn proposed(proposer: Proposer) {
    proposal(proposer, "proposed");
}

pub(super) fn confirmed(proposer: Proposer) {
    proposal(proposer, "confirmed");
}

fn proposal(proposer: Proposer, outcome: &'static str) {
    counter!(PROPOSALS, "proposer" => proposer.0, "outcome" => outcome).increment(1);
}
