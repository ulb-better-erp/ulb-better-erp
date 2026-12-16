//! An SLA and the deadline it gives (TKT-05, "Fristen via SLA und weitere
//! Bedingungen"): the time to resolve, counted around the clock or only in
//! service hours (weekdays and hours of the day, minus holidays), in the
//! library's time zone, so a request at Friday 15:00 with four service hours
//! is due on Monday at 11:00 and a change to summer time moves nothing.

use jiff::civil::{Date, Time, Weekday};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, ZonedDateTime as Zoned};
use serde::{Deserialize, Serialize};

/// The library's time zone: service hours are its wall clock.
pub const ZONE: &str = "Europe/Berlin";

/// Longest time to resolve: 90 days, in minutes.
pub const MAX_MINUTES: u32 = 90 * 24 * 60;

/// Most holidays one SLA lists.
pub const MAX_HOLIDAYS: usize = 60;

/// When the clock of an SLA runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Clock {
    /// Around the clock.
    Always {},
    /// Only in service hours.
    ServiceHours(ServiceHours),
}

/// Service hours: the same hours on each of the days, none on holidays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceHours {
    /// ISO weekdays, 1 = Monday to 7 = Sunday.
    pub days: Vec<u8>,
    /// Start of the day's hours, minutes after midnight.
    pub from: u16,
    /// End of the day's hours, minutes after midnight.
    pub to: u16,
    /// Days without service, such as public holidays.
    #[serde(default)]
    pub holidays: Vec<Date>,
}

/// An SLA: the time to resolve and when its clock runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sla {
    /// Minutes to resolve, counted while the clock runs.
    pub resolve_minutes: u32,
    pub clock: Clock,
}

/// What is wrong with an SLA.
///
/// # Errors
///
/// A time to resolve of zero or past [`MAX_MINUTES`]; service hours with no
/// day, an unknown day, a day listed twice, hours that end before they start
/// or past midnight, or too many holidays.
pub fn check(sla: &Sla) -> Result<(), String> {
    if sla.resolve_minutes == 0 || sla.resolve_minutes > MAX_MINUTES {
        return Err(format!("resolve_minutes is 1 to {MAX_MINUTES}"));
    }
    let Clock::ServiceHours(hours) = &sla.clock else {
        return Ok(());
    };
    if hours.days.is_empty() {
        return Err("service hours need at least one day".to_owned());
    }
    for (index, day) in hours.days.iter().enumerate() {
        if !(1..=7).contains(day) {
            return Err(format!("day {day} is no weekday (1 = Monday to 7 = Sunday)"));
        }
        if hours.days[..index].contains(day) {
            return Err(format!("day {day} is listed twice"));
        }
    }
    if hours.to > 24 * 60 || hours.from >= hours.to {
        return Err("service hours end after they start and by midnight".to_owned());
    }
    if hours.holidays.len() > MAX_HOLIDAYS {
        return Err(format!("an SLA lists at most {MAX_HOLIDAYS} holidays"));
    }
    Ok(())
}

fn zone() -> TimeZone {
    TimeZone::get(ZONE).unwrap_or(TimeZone::UTC)
}

fn at(date: Date, minute: u16, zone: &TimeZone) -> Result<Zoned, String> {
    let time = Time::new(
        i8::try_from(minute / 60).unwrap_or(0),
        i8::try_from(minute % 60).unwrap_or(0),
        0,
        0,
    )
    .map_err(|error| error.to_string())?;
    date.to_datetime(time)
        .to_zoned_datetime(zone.clone())
        .map_err(|error| error.to_string())
}

fn serves(hours: &ServiceHours, date: Date) -> bool {
    let day = u8::try_from(date.weekday().to_monday_one_offset()).unwrap_or(0);
    hours.days.contains(&day) && !hours.holidays.contains(&date)
}

/// The deadline of a request opened at `opened` under `sla`.
///
/// # Errors
///
/// An SLA that [`check`] refuses, or a deadline past the calendar.
pub fn due(opened: Timestamp, sla: &Sla) -> Result<Timestamp, String> {
    check(sla)?;
    let hours = match &sla.clock {
        Clock::Always {} => {
            return opened
                .checked_add(i64::from(sla.resolve_minutes).minutes())
                .map_err(|error| error.to_string());
        }
        Clock::ServiceHours(hours) => hours,
    };
    let zone = zone();
    let mut left = i64::from(sla.resolve_minutes);
    let mut cursor = opened.to_zoned_datetime(zone.clone());
    // At most a year of days: holidays and few weekdays cannot stretch a
    // 90-day SLA past it.
    for _ in 0..(366 + MAX_MINUTES / 60) {
        let date = cursor.date();
        if serves(hours, date) {
            let start = at(date, hours.from, &zone)?;
            let end = at(date, hours.to, &zone)?;
            let begin = if cursor.timestamp() > start.timestamp() {
                cursor.clone()
            } else {
                start
            };
            if begin.timestamp() < end.timestamp() {
                let available = (end.timestamp().as_second() - begin.timestamp().as_second()) / 60;
                if left <= available {
                    return begin
                        .timestamp()
                        .checked_add(left.minutes())
                        .map_err(|error| error.to_string());
                }
                left -= available;
            }
        }
        let next = date.tomorrow().map_err(|error| error.to_string())?;
        cursor = at(next, 0, &zone)?;
    }
    Err("the deadline lies past a year of service days".to_owned())
}

/// Weekday names for messages and the page.
#[must_use]
pub fn weekday(day: u8) -> Option<&'static str> {
    let weekday = Weekday::from_monday_one_offset(i8::try_from(day).ok()?).ok()?;
    Some(match weekday {
        Weekday::Monday => "Montag",
        Weekday::Tuesday => "Dienstag",
        Weekday::Wednesday => "Mittwoch",
        Weekday::Thursday => "Donnerstag",
        Weekday::Friday => "Freitag",
        Weekday::Saturday => "Samstag",
        Weekday::Sunday => "Sonntag",
    })
}

fn clock_time(minute: u16) -> String {
    format!("{}:{:02}", minute / 60, minute % 60)
}

fn duration(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, rest) => format!("{rest} Minuten"),
        (1, 0) => "1 Stunde".to_owned(),
        (1, rest) => format!("1 Stunde {rest} Minuten"),
        (hours, 0) => format!("{hours} Stunden"),
        (hours, rest) => format!("{hours} Stunden {rest} Minuten"),
    }
}

/// The SLA in German words, as the catalog shows it: "8 Stunden in den
/// Servicezeiten Montag bis Freitag 8:00 bis 16:00 (2 Feiertage)".
#[must_use]
pub fn describe(sla: &Sla) -> String {
    let time = duration(sla.resolve_minutes);
    match &sla.clock {
        Clock::Always {} => format!("{time} rund um die Uhr"),
        Clock::ServiceHours(hours) => {
            let mut days: Vec<u8> = hours.days.clone();
            days.sort_unstable();
            let consecutive = days.windows(2).all(|pair| pair[1] == pair[0] + 1);
            let names: Vec<&str> = days.iter().filter_map(|day| weekday(*day)).collect();
            let span = match (names.first(), names.last()) {
                (Some(first), Some(last)) if consecutive && names.len() > 2 => format!("{first} bis {last}"),
                _ => names.join(", "),
            };
            let holidays = match hours.holidays.len() {
                0 => String::new(),
                1 => " (1 Feiertag)".to_owned(),
                count => format!(" ({count} Feiertage)"),
            };
            format!(
                "{time} in den Servicezeiten {span} {} bis {}{holidays}",
                clock_time(hours.from),
                clock_time(hours.to)
            )
        }
    }
}
