use metrics::{Unit, counter, describe_counter};

use super::api::Event;

const EVENTS: &str = "arboters_zulip_events_total";
const QUEUE_REGISTRATIONS: &str = "arboters_zulip_event_queue_registrations_total";

pub fn describe() {
    describe_counter!(
        EVENTS,
        Unit::Count,
        "Events read from Zulip's event queue, by kind"
    );
    describe_counter!(
        QUEUE_REGISTRATIONS,
        Unit::Count,
        "Event queues registered with Zulip, the first one and each one after a queue expired or failed"
    );
}

pub(super) fn event_read(event: &Event) {
    counter!(EVENTS, "event" => kind_of(event)).increment(1);
}

const fn kind_of(event: &Event) -> &'static str {
    match event {
        Event::Message(_) => "message",
        Event::Edit(_) => "edit",
        Event::Joined(_) => "joined",
        Event::Reaction(_) => "reaction",
    }
}

pub(super) fn queue_registered() {
    counter!(QUEUE_REGISTRATIONS).increment(1);
}
