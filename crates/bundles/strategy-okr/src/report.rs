//! Second slice (#99; STR-08 to STR-10): check-ins of a team into one
//! central report, measures with their work items as numbers only, and a
//! roadmap of the measures by quarter.
//!
//! * **Check-in (STR-08):** the team checks in together: every member of
//!   the unit records the value reached with a note, as does whoever
//!   writes the unit's OKR ([`may_check_in`]). The report shows per key
//!   result the latest value, the change since the check-in before and
//!   whether the last one is older than [`STALE_DAYS`] ([`trend`]).
//! * **Measures (STR-09):** work items are linked by their IDs (`WI-12`)
//!   and shown only as counts ([`item_numbers`]).
//! * **Roadmap (STR-10):** a measure may name the quarter it is planned
//!   for, inside its objective's period ([`quarter`]).

use ulb_core::org::roles::Actor;
use ulb_core::org::{OrgTree, UnitId};
use ulb_core::reference::RefId;

use crate::{OkrError, Part, Period};

/// Longest note of a check-in, in characters.
pub const MAX_NOTE_CHARS: usize = 1000;

/// Most check-ins kept per key result [V]: a weekly check-in for almost
/// four years; the limit only stops mass writes.
pub const MAX_CHECK_INS: usize = 200;

/// Most work items linked to one measure [V]; also the most IDs one
/// request may name (`ulb_core::reference::MAX_RESOLVE`).
pub const MAX_ITEMS: usize = 50;

/// Days after which a key result's last check-in counts as stale [V]:
/// OKR teams check in weekly or every other week.
pub const STALE_DAYS: i64 = 14;

/// A trimmed note; line breaks are kept.
///
/// # Errors
///
/// [`OkrError::Note`].
pub fn note(text: &str) -> Result<String, OkrError> {
    let text = text.trim();
    if text.chars().count() > MAX_NOTE_CHARS || text.chars().any(|ch| ch.is_control() && ch != '\n' && ch != '\t') {
        return Err(OkrError::Note);
    }
    Ok(text.to_owned())
}

/// Whether the actor checks in for `unit`: a member of the unit (the team
/// together, STR-08) or a holder of `write_key` there.
#[must_use]
pub fn may_check_in(tree: &OrgTree, actor: &Actor, write_key: &str, unit: UnitId) -> bool {
    actor.units.contains(&unit) || actor.holds(tree, write_key, unit)
}

/// The quarters a period covers, in order.
#[must_use]
pub fn quarters(period: Period) -> Vec<Period> {
    let range = match period.part() {
        Part::Year => 1..=4,
        Part::Half(half) => (half * 2 - 1)..=(half * 2),
        Part::Quarter(quarter) => quarter..=quarter,
    };
    range
        .map(|quarter| Period {
            year: period.year(),
            part: Part::Quarter(quarter),
        })
        .collect()
}

/// The planned quarter of a measure: empty for none, else a quarter
/// inside the objective's `period`.
///
/// # Errors
///
/// [`OkrError::Quarter`].
pub fn quarter(text: &str, period: Period) -> Result<Option<Period>, OkrError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let quarter = Period::parse(text).map_err(|_| OkrError::Quarter)?;
    if matches!(quarter.part(), Part::Quarter(_)) && quarter.within(period) {
        Ok(Some(quarter))
    } else {
        Err(OkrError::Quarter)
    }
}

/// The work item numbers of `ids` (`WI-12`), distinct, in the given order.
///
/// # Errors
///
/// [`OkrError::Items`] for an ID of another type or a malformed one,
/// [`OkrError::TooMany`] beyond [`MAX_ITEMS`].
pub fn item_numbers(ids: &[String], prefix: &str) -> Result<Vec<u64>, OkrError> {
    let mut numbers = Vec::new();
    for id in ids {
        let id: RefId = id.trim().parse().map_err(|_| OkrError::Items)?;
        if id.prefix() != prefix {
            return Err(OkrError::Items);
        }
        if !numbers.contains(&id.number()) {
            numbers.push(id.number());
        }
    }
    if numbers.len() > MAX_ITEMS {
        return Err(OkrError::TooMany(MAX_ITEMS));
    }
    Ok(numbers)
}

/// How a key result moved, from its check-ins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trend {
    /// The value of the latest check-in.
    pub last: Option<f64>,
    /// The change since the check-in before it.
    pub change: Option<f64>,
    /// Whether the latest check-in is missing or older than [`STALE_DAYS`].
    pub stale: bool,
}

/// The trend of check-ins given as `(value, unix second)`, oldest first,
/// seen at `now` (unix second).
#[must_use]
pub fn trend(check_ins: &[(f64, i64)], now: i64) -> Trend {
    let last = check_ins.last();
    let previous = check_ins.len().checked_sub(2).and_then(|at| check_ins.get(at));
    Trend {
        last: last.map(|(value, _)| *value),
        change: last.zip(previous).map(|((last, _), (before, _))| last - before),
        stale: last.is_none_or(|(_, at)| now - at > STALE_DAYS * 86_400),
    }
}

#[cfg(test)]
#[path = "report_tests.rs"]
mod tests;
