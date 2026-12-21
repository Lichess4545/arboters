use metrics::{Unit, counter, describe_counter};

use super::Linking;

const SHOWN: &str = "arboters_sign_ups_shown_total";

pub fn describe() {
    describe_counter!(
        SHOWN,
        Unit::Count,
        "Sign-up announcements reacted on, by how the user who joined was linked"
    );
}

pub(super) fn shown(linking: Linking) {
    let linking = match linking {
        Linking::Automatic => "automatic",
        Linking::Waiting => "waiting",
        Linking::ByHand => "by_hand",
    };
    counter!(SHOWN, "linking" => linking).increment(1);
}
