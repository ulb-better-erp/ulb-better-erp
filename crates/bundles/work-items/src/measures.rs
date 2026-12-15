//! Measures across teams (WI-09, #24): work that several teams do becomes
//! one measure with one work item per team. Each part keeps its team's
//! forecast (the day the team expects to finish); the measure's forecast
//! follows the slowest open part.

use std::fmt;

/// Most parts (teams) one measure has; more is a mass action.
pub const MAX_PARTS: usize = 20;

/// Most characters of a measure's title.
pub const MAX_TITLE_CHARS: usize = 200;

/// One part of a measure: a work item of one team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// The work item's number.
    pub item: u64,
    /// Its team (org unit).
    pub team: u64,
    /// Whether the work item is closed.
    pub done: bool,
    /// The team's forecast, `YYYY-MM-DD`.
    pub forecast: Option<String>,
}

/// When the measure is expected to be done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Forecast {
    /// Every part is done.
    Done,
    /// The latest forecast of the open parts, and the part it comes from.
    On { date: String, slowest: u64 },
    /// An open part has no forecast yet (or the measure has no part): it
    /// could be the slowest, so the measure has none either.
    Unknown { missing: Vec<u64> },
}

/// The forecast of a measure with `parts`: the latest day of its open
/// parts; unknown while an open part has none.
#[must_use]
pub fn forecast(parts: &[Part]) -> Forecast {
    if parts.is_empty() {
        return Forecast::Unknown { missing: Vec::new() };
    }
    let open: Vec<&Part> = parts.iter().filter(|part| !part.done).collect();
    let missing: Vec<u64> = open
        .iter()
        .filter(|part| part.forecast.is_none())
        .map(|part| part.item)
        .collect();
    if !missing.is_empty() {
        return Forecast::Unknown { missing };
    }
    // ISO dates order like strings; the smaller number wins a tie.
    open.iter()
        .filter_map(|part| part.forecast.as_ref().map(|date| (date, part.item)))
        .max_by(|left, right| left.0.cmp(right.0).then(right.1.cmp(&left.1)))
        .map_or(Forecast::Done, |(date, item)| Forecast::On {
            date: date.clone(),
            slowest: item,
        })
}

/// Why a change of a measure is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeasureError {
    /// The title is blank or too long.
    Title,
    /// The measure has a work item of this team already.
    SameTeam,
    /// The work item is part of a measure already.
    AlreadyInMeasure,
    /// The work item is part of no measure.
    NoMeasure,
    /// The measure has [`MAX_PARTS`] parts.
    TooMany,
    /// The forecast is not a day `YYYY-MM-DD`.
    Date,
}

impl MeasureError {
    /// The HTTP status on both doors.
    #[must_use]
    pub const fn status(self) -> u16 {
        match self {
            Self::Title | Self::Date | Self::TooMany => 422,
            Self::SameTeam | Self::AlreadyInMeasure | Self::NoMeasure => 409,
        }
    }
}

impl fmt::Display for MeasureError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Title => "Der Titel einer Maßnahme hat 1 bis 200 Zeichen.",
            Self::SameTeam => "Die Maßnahme hat schon ein Arbeitspaket dieses Teams.",
            Self::AlreadyInMeasure => "Das Arbeitspaket gehört schon zu einer Maßnahme.",
            Self::NoMeasure => "Das Arbeitspaket gehört zu keiner Maßnahme.",
            Self::TooMany => "Eine Maßnahme hat höchstens 20 Teams.",
            Self::Date => "Die Prognose ist ein Tag im Format JJJJ-MM-TT.",
        })
    }
}

/// The trimmed title.
///
/// # Errors
///
/// [`MeasureError::Title`] for a blank title or one over
/// [`MAX_TITLE_CHARS`] characters.
pub fn check_title(title: &str) -> Result<String, MeasureError> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
        return Err(MeasureError::Title);
    }
    Ok(title.to_owned())
}

/// Whether a work item of `team` may join a measure with `parts`: one
/// work item per team, at most [`MAX_PARTS`].
///
/// # Errors
///
/// [`MeasureError::SameTeam`] or [`MeasureError::TooMany`].
pub fn check_new_part(parts: &[Part], team: u64) -> Result<(), MeasureError> {
    if parts.iter().any(|part| part.team == team) {
        return Err(MeasureError::SameTeam);
    }
    if parts.len() >= MAX_PARTS {
        return Err(MeasureError::TooMany);
    }
    Ok(())
}

/// The forecast day, checked: `YYYY-MM-DD`, a real day of the years
/// 2000 to 2999.
///
/// # Errors
///
/// [`MeasureError::Date`] for anything else.
pub fn check_date(date: &str) -> Result<String, MeasureError> {
    let bytes = date.as_bytes();
    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = date.get(range)?;
        if part.bytes().all(|byte| byte.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(MeasureError::Date);
    }
    let (Some(year), Some(month), Some(day)) = (digits(0..4), digits(5..7), digits(8..10)) else {
        return Err(MeasureError::Date);
    };
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(MeasureError::Date),
    };
    if !(2000..=2999).contains(&year) || day == 0 || day > days {
        return Err(MeasureError::Date);
    }
    Ok(date.to_owned())
}

#[cfg(test)]
#[path = "measures_tests.rs"]
mod tests;
