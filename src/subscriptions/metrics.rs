use metrics::{Unit, counter, describe_counter};

use super::Event;

const NOTIFICATIONS: &str = "arboters_notifications_total";

pub fn describe() {
    describe_counter!(
        NOTIFICATIONS,
        Unit::Count,
        "Notifications sent to subscribers, by event and whether they were delivered"
    );
}

pub(super) fn notification_delivered(event: Event) {
    notification(event, "delivered");
}

pub(super) fn notification_failed(event: Event) {
    notification(event, "failed");
}

fn notification(event: Event, outcome: &'static str) {
    counter!(NOTIFICATIONS, "event" => event_label(event), "outcome" => outcome).increment(1);
}

const fn event_label(event: Event) -> &'static str {
    match event {
        Event::Started => "started",
        Event::Finished => "finished",
        Event::Scheduled => "scheduled",
    }
}
