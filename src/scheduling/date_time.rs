use time::format_description::well_known::Rfc3339;
use time::{Date, Month, OffsetDateTime, Time, UtcOffset, Weekday};

// https://zulip.com/help/global-times
const GLOBAL_TIME: &str = "time:";

const IGNORED: [&str; 24] = [
    "-",
    "\u{2013}",
    "at",
    "on",
    "for",
    "gmt",
    "gmt.",
    "gmt:",
    "utc",
    "utc.",
    "utc:",
    "schedule",
    "schedule:",
    "scheduled",
    "rescheduled",
    "reschedule",
    "reschedule:",
    "to",
    "v",
    "vs",
    "versus",
    "white",
    "black",
    "pieces",
];
const ZONES: [&str; 2] = ["gmt", "utc"];
const SEPARATORS: [char; 3] = ['/', ':', '.'];
const ORDINAL_SUFFIXES: [&str; 4] = ["st", "nd", "rd", "th"];

const WEEKDAYS: [(&str, Weekday); 25] = [
    ("monday", Weekday::Monday),
    ("mon", Weekday::Monday),
    ("mo", Weekday::Monday),
    ("tuesday", Weekday::Tuesday),
    ("tues", Weekday::Tuesday),
    ("tue", Weekday::Tuesday),
    ("tu", Weekday::Tuesday),
    ("wednesday", Weekday::Wednesday),
    ("weds", Weekday::Wednesday),
    ("wed", Weekday::Wednesday),
    ("we", Weekday::Wednesday),
    ("thursday", Weekday::Thursday),
    ("thurs", Weekday::Thursday),
    ("thur", Weekday::Thursday),
    ("thu", Weekday::Thursday),
    ("th", Weekday::Thursday),
    ("friday", Weekday::Friday),
    ("fri", Weekday::Friday),
    ("fr", Weekday::Friday),
    ("saturday", Weekday::Saturday),
    ("sat", Weekday::Saturday),
    ("sa", Weekday::Saturday),
    ("sunday", Weekday::Sunday),
    ("sun", Weekday::Sunday),
    ("su", Weekday::Sunday),
];

const MONTHS: [(&str, Month); 24] = [
    ("january", Month::January),
    ("jan", Month::January),
    ("february", Month::February),
    ("feb", Month::February),
    ("march", Month::March),
    ("mar", Month::March),
    ("april", Month::April),
    ("apr", Month::April),
    ("may", Month::May),
    ("june", Month::June),
    ("jun", Month::June),
    ("july", Month::July),
    ("jul", Month::July),
    ("august", Month::August),
    ("aug", Month::August),
    ("september", Month::September),
    ("sept", Month::September),
    ("sep", Month::September),
    ("october", Month::October),
    ("oct", Month::October),
    ("november", Month::November),
    ("nov", Month::November),
    ("december", Month::December),
    ("dec", Month::December),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub starts: OffsetDateTime,
    pub ends: OffsetDateTime,
}

impl Window {
    fn contains(&self, at: OffsetDateTime) -> bool {
        self.starts <= at && at <= self.ends
    }

    fn days(&self) -> impl Iterator<Item = Date> {
        let last = self.ends.date();
        std::iter::successors(Some(self.starts.date()), |day| day.next_day())
            .take_while(move |day| *day <= last)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    Within(OffsetDateTime),
    Outside(OffsetDateTime),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Number {
    value: u16,
    digits: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Meridiem {
    Am,
    Pm,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Numbers(Vec<Number>),
    Weekday(Weekday),
    Month(Month),
    Ordinal(u8),
    Meridiem(Meridiem),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Element {
    Number(Number),
    Month(Month),
    Day(u8),
}

pub fn read(words: &[&str], window: Window, now: OffsetDateTime) -> Option<Reading> {
    let words = meaningful(words);
    global_time(&words).map_or_else(
        || written_time(&words, window, now),
        |at| Some(placed(at, window)),
    )
}

fn meaningful<'a>(words: &[&'a str]) -> Vec<&'a str> {
    words
        .iter()
        .copied()
        .filter(|word| !IGNORED.contains(&word.to_lowercase().as_str()))
        .collect()
}

fn global_time(words: &[&str]) -> Option<OffsetDateTime> {
    let [word] = words else {
        return None;
    };
    let at = word.strip_prefix(GLOBAL_TIME)?;
    let at = OffsetDateTime::parse(at, &Rfc3339).ok()?;
    Some(at.to_offset(UtcOffset::UTC))
}

fn placed(at: OffsetDateTime, window: Window) -> Reading {
    if window.contains(at) {
        Reading::Within(at)
    } else {
        Reading::Outside(at)
    }
}

fn written_time(words: &[&str], window: Window, now: OffsetDateTime) -> Option<Reading> {
    let pieces = pieces_of(words)?;
    let candidates = candidates(&pieces, window, now);
    let mut within = candidates.iter().copied().filter(|at| window.contains(*at));
    let first_within = within.clone().next();
    within
        .find(|at| *at >= now)
        .or(first_within)
        .map(Reading::Within)
        .or_else(|| candidates.first().copied().map(Reading::Outside))
}

fn pieces_of(words: &[&str]) -> Option<Vec<Piece>> {
    let mut pieces = Vec::new();
    for word in words {
        pieces.extend(pieces_of_word(&normalized(word))?);
    }
    (!pieces.is_empty()).then_some(pieces)
}

fn normalized(word: &str) -> String {
    let mut word = word.to_lowercase();
    for zone in ZONES {
        word = word.replace(zone, "");
    }
    word.replace(SEPARATORS, "-")
}

fn pieces_of_word(word: &str) -> Option<Vec<Piece>> {
    if word.is_empty() {
        return Some(Vec::new());
    }
    if let Some(meridiem) = meridiem(word) {
        return Some(vec![Piece::Meridiem(meridiem)]);
    }
    if let Some(piece) = named(word).or_else(|| ordinal(word).map(Piece::Ordinal)) {
        return Some(vec![piece]);
    }
    if let Some((time, meridiem)) = with_meridiem(word) {
        return Some(vec![
            Piece::Numbers(numbers(time)?),
            Piece::Meridiem(meridiem),
        ]);
    }
    Some(vec![Piece::Numbers(numbers(word)?)])
}

fn meridiem(word: &str) -> Option<Meridiem> {
    match word {
        "am" => Some(Meridiem::Am),
        "pm" => Some(Meridiem::Pm),
        _ => None,
    }
}

fn with_meridiem(word: &str) -> Option<(&str, Meridiem)> {
    ["am", "pm"].into_iter().find_map(|suffix| {
        let time = word.strip_suffix(suffix)?;
        Some((time, meridiem(suffix)?))
    })
}

fn named(word: &str) -> Option<Piece> {
    WEEKDAYS
        .iter()
        .find(|(name, _)| *name == word)
        .map(|(_, weekday)| Piece::Weekday(*weekday))
        .or_else(|| {
            MONTHS
                .iter()
                .find(|(name, _)| *name == word)
                .map(|(_, month)| Piece::Month(*month))
        })
}

fn ordinal(word: &str) -> Option<u8> {
    let day = ORDINAL_SUFFIXES
        .iter()
        .find_map(|suffix| word.strip_suffix(suffix))?;
    match number(day)? {
        Number {
            value,
            digits: 1..=2,
        } => u8::try_from(value).ok(),
        Number { .. } => None,
    }
}

fn numbers(word: &str) -> Option<Vec<Number>> {
    word.split('-').map(number).collect()
}

fn number(part: &str) -> Option<Number> {
    let digits = part.len();
    if !(1..=4).contains(&digits) || !part.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(Number {
        value: part.parse().ok()?,
        digits,
    })
}

fn candidates(pieces: &[Piece], window: Window, now: OffsetDateTime) -> Vec<OffsetDateTime> {
    splits(pieces)
        .into_iter()
        .filter_map(|(time, date)| Some((time_of(time)?, date)))
        .flat_map(|(time, date)| {
            dates_of(date, window, now)
                .into_iter()
                .map(move |day| day.with_time(time).assume_utc())
        })
        .collect()
}

fn splits(pieces: &[Piece]) -> Vec<(&[Piece], &[Piece])> {
    let time_length = |time: &[Piece]| match time {
        [Piece::Numbers(_), Piece::Meridiem(_), ..] => 2,
        _ => 1,
    };
    let last = match pieces {
        [.., Piece::Numbers(_), Piece::Meridiem(_)] => 2,
        _ => 1,
    };
    let first = time_length(pieces);
    let mut splits = Vec::new();
    if let Some(at) = pieces.len().checked_sub(last) {
        let (date, time) = pieces.split_at(at);
        splits.push((time, date));
    }
    if let Some((time, date)) = pieces.split_at_checked(first) {
        splits.push((time, date));
    }
    splits
}

fn time_of(pieces: &[Piece]) -> Option<Time> {
    match pieces {
        [Piece::Numbers(numbers)] => clock(numbers, None),
        [Piece::Numbers(numbers), Piece::Meridiem(meridiem)] => clock(numbers, Some(*meridiem)),
        _ => None,
    }
}

fn clock(numbers: &[Number], meridiem: Option<Meridiem>) -> Option<Time> {
    let (hour, minute) = match (numbers, meridiem) {
        (
            [
                Number {
                    value,
                    digits: 3..=4,
                },
            ],
            _,
        ) => (value / 100, value % 100),
        ([Number { value, digits: 2 }], _) | ([Number { value, digits: 1 }], Some(_)) => {
            (*value, 0)
        }
        (
            [
                hour @ Number { digits: 1..=2, .. },
                minute @ Number { digits: 2, .. },
            ],
            _,
        ) => (hour.value, minute.value),
        _ => return None,
    };
    let hour = match meridiem {
        None => hour,
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(Meridiem::Am) => hour % 12,
        Some(Meridiem::Pm) => hour % 12 + 12,
    };
    Time::from_hms(u8::try_from(hour).ok()?, u8::try_from(minute).ok()?, 0).ok()
}

fn dates_of(pieces: &[Piece], window: Window, now: OffsetDateTime) -> Vec<Date> {
    let mut weekdays = pieces.iter().filter_map(|piece| match piece {
        Piece::Weekday(weekday) => Some(*weekday),
        _ => None,
    });
    let weekday = weekdays.next();
    if weekdays.next().is_some() {
        return Vec::new();
    }
    let Some(elements) = elements_of(pieces) else {
        return Vec::new();
    };
    let years = implicit_years(window, now);
    match elements.as_slice() {
        [] => weekday.map_or_else(Vec::new, |weekday| {
            window
                .days()
                .filter(|day| day.weekday() == weekday)
                .collect()
        }),
        [Element::Day(day)] => window.days().filter(|date| date.day() == *day).collect(),
        [Element::Number(first), Element::Number(second)] => [(first, second), (second, first)]
            .into_iter()
            .flat_map(|(month, day)| {
                years
                    .iter()
                    .filter_map(move |year| numeric(Some(*year), *month, *day))
            })
            .collect(),
        [
            Element::Number(first),
            Element::Number(second),
            Element::Number(third),
        ] => [
            (first, second, third),
            (first, third, second),
            (third, first, second),
            (third, second, first),
        ]
        .into_iter()
        .filter_map(|(year, month, day)| numeric(explicit_year(*year), *month, *day))
        .collect(),
        [Element::Month(month), day] | [day, Element::Month(month)] => years
            .iter()
            .filter_map(|year| named_month(*year, *month, *day))
            .collect(),
        [Element::Month(month), day, Element::Number(year)]
        | [day, Element::Month(month), Element::Number(year)]
        | [Element::Number(year), Element::Month(month), day]
        | [Element::Number(year), day, Element::Month(month)] => explicit_year(*year)
            .and_then(|year| named_month(year, *month, *day))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

fn elements_of(pieces: &[Piece]) -> Option<Vec<Element>> {
    let mut elements = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Weekday(_) => {}
            Piece::Numbers(numbers) => {
                elements.extend(numbers.iter().copied().map(Element::Number));
            }
            Piece::Month(month) => elements.push(Element::Month(*month)),
            Piece::Ordinal(day) => elements.push(Element::Day(*day)),
            Piece::Meridiem(_) => return None,
        }
    }
    Some(elements)
}

fn implicit_years(window: Window, now: OffsetDateTime) -> Vec<i32> {
    let mut years = Vec::new();
    for year in [now.year(), window.starts.year(), window.ends.year()] {
        if !years.contains(&year) {
            years.push(year);
        }
    }
    years
}

fn explicit_year(year: Number) -> Option<i32> {
    match year.digits {
        4 => Some(i32::from(year.value)),
        2 => Some(2000 + i32::from(year.value)),
        _ => None,
    }
}

fn numeric(year: Option<i32>, month: Number, day: Number) -> Option<Date> {
    let month = small(month)?;
    let day = small(day)?;
    Date::from_calendar_date(year?, Month::try_from(month).ok()?, day).ok()
}

fn named_month(year: i32, month: Month, day: Element) -> Option<Date> {
    let day = match day {
        Element::Day(day) => day,
        Element::Number(number) => small(number)?,
        Element::Month(_) => return None,
    };
    Date::from_calendar_date(year, month, day).ok()
}

fn small(number: Number) -> Option<u8> {
    match number.digits {
        1..=2 => u8::try_from(number.value).ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
