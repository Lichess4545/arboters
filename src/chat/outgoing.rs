use std::fmt::Display;

use kameo::Reply;
use time::{OffsetDateTime, UtcOffset};

#[derive(Clone, Debug, PartialEq, Eq, Reply)]
pub struct OutgoingMessage {
    markdown: String,
}

impl OutgoingMessage {
    /// ```
    /// use arboters::chat::OutgoingMessage;
    ///
    /// assert_eq!(OutgoingMessage::new("**hello**".to_owned()).markdown(), "**hello**");
    /// ```
    #[must_use]
    pub const fn new(markdown: String) -> Self {
        Self { markdown }
    }

    #[must_use]
    pub fn markdown(&self) -> &str {
        &self.markdown
    }
}

/// ```
/// use arboters::chat::global_time;
/// use time::macros::datetime;
///
/// assert_eq!(
///     global_time(datetime!(2026-11-11 20:00 +02:00)),
///     "<time:2026-11-11T18:00:00+00:00>"
/// );
/// ```
#[must_use]
pub fn global_time(at: OffsetDateTime) -> String {
    let at = at.to_offset(UtcOffset::UTC);
    format!(
        "<time:{:04}-{:02}-{:02}T{:02}:{:02}:{:02}+00:00>",
        at.year(),
        u8::from(at.month()),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    )
}

/// ```
/// use arboters::chat::silent_mention;
///
/// assert_eq!(silent_mention(&"alice"), "@_**alice**");
/// ```
#[must_use]
pub fn silent_mention(name: &impl Display) -> String {
    format!("@_**{name}**")
}
