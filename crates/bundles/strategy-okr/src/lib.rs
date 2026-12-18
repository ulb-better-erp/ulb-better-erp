//! Bundle `strategy-okr` (#97, first slice #98; STR-01, STR-03 to STR-06):
//! strategy and OKR per organisation unit, free of the web framework
//! (`okf/architecture/strategy-okr.md`).
//!
//! * **Objectives** belong to one unit and one [`Period`] (a year, a half
//!   or a quarter). Every unit may set its own, staff units included
//!   (STR-05); the objectives of the root are the strategy (STR-03).
//! * **Contribution:** an objective may name one objective of a unit above
//!   its own whose period contains its own ([`may_contribute`]), so the
//!   strategy breaks down from the directorate through the divisions to
//!   the departments without being handed down as orders.
//! * **Key results** measure an objective from a baseline to a target
//!   ([`values`], [`progress`]); **measures** are derived below an
//!   objective by its unit's head (STR-04, STR-06).
//! * **Release (STR-06):** the OKR of a unit for a period is released by
//!   the unit directly above ([`approver_unit`]); the root's strategy needs
//!   no release. Whoever wrote the set never releases it, and any later
//!   change takes the release back ([`check_release`]).

pub mod report;

use std::collections::BTreeSet;
use std::fmt;

use thiserror::Error;
use ulb_core::org::roles::Actor;
use ulb_core::org::{OrgTree, UnitId};

/// The bundle's key.
pub const KEY: &str = "strategy-okr";

/// The ID prefix of an objective, such as `OKR-12`.
pub const PREFIX: &str = "OKR";

/// Most objectives of one unit in one period [V]: OKR practice keeps three
/// to five; the limit only stops mass writes.
pub const MAX_OBJECTIVES: usize = 12;

/// Most key results of one objective [V].
pub const MAX_KEY_RESULTS: usize = 8;

/// Most measures below one objective [V].
pub const MAX_MEASURES: usize = 30;

/// Longest title of an objective, key result or measure, in characters.
pub const MAX_TITLE_CHARS: usize = 200;

/// Longest description, in characters.
pub const MAX_DESCRIPTION_CHARS: usize = 4000;

/// Earliest and latest year a period may name.
const YEARS: std::ops::RangeInclusive<u16> = 2000..=2100;

/// Why a write is refused, as the form shows it.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum OkrError {
    /// Not `2027`, `2027-H1` or `2027-Q3`.
    #[error("Zeitraum wie 2027, 2027-H1 oder 2027-Q3 angeben.")]
    Period,
    /// Empty, too long or with control characters.
    #[error("Titel mit 1 bis 200 Zeichen angeben.")]
    Title,
    /// Too long or with control characters.
    #[error("Beschreibung mit höchstens 4000 Zeichen angeben.")]
    Description,
    /// Not a finite number.
    #[error("Eine Zahl angeben.")]
    Value,
    /// Baseline and target are the same: nothing to measure.
    #[error("Ausgangswert und Zielwert müssen sich unterscheiden.")]
    SameValues,
    /// A limit of [`MAX_OBJECTIVES`], [`MAX_KEY_RESULTS`] or [`MAX_MEASURES`].
    #[error("Höchstens {0} Einträge.")]
    TooMany(usize),
    /// The named objective is not of a unit above or not of a containing period.
    #[error("Nur ein Ziel einer übergeordneten Einheit im selben Zeitraum.")]
    Contribution,
    /// The root's strategy has no release.
    #[error("Die Strategie der obersten Einheit braucht keine Freigabe.")]
    NoRelease,
    /// The actor does not hold the release key on the unit above.
    #[error("Freigeben darf nur die Leitung der übergeordneten Einheit.")]
    NotAbove,
    /// The actor wrote the set (four-eyes rule).
    #[error("Wer die OKR geschrieben hat, gibt sie nicht frei.")]
    Writer,
    /// Too long or with control characters.
    #[error("Notiz mit höchstens 1000 Zeichen angeben.")]
    Note,
    /// Not a quarter inside the objective's period.
    #[error("Ein Quartal im Zeitraum des Ziels angeben, wie 2027-Q2.")]
    Quarter,
    /// Not an ID of a work item.
    #[error("Work Items mit ihrer ID angeben, wie WI-12.")]
    Items,
}

/// The part of a year a period covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// The whole year.
    Year,
    /// A half, 1 or 2.
    Half(u8),
    /// A quarter, 1 to 4.
    Quarter(u8),
}

/// A period of objectives: a year, a half or a quarter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Period {
    year: u16,
    part: Part,
}

impl Period {
    /// Reads `2027`, `2027-H1` or `2027-Q3`.
    ///
    /// # Errors
    ///
    /// [`OkrError::Period`].
    pub fn parse(text: &str) -> Result<Self, OkrError> {
        let (year, rest) = text
            .split_once('-')
            .map_or((text, None), |(year, rest)| (year, Some(rest)));
        if year.len() != 4 || !year.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(OkrError::Period);
        }
        let year: u16 = year.parse().map_err(|_| OkrError::Period)?;
        if !YEARS.contains(&year) {
            return Err(OkrError::Period);
        }
        let part = match rest {
            None => Part::Year,
            Some("H1") => Part::Half(1),
            Some("H2") => Part::Half(2),
            Some("Q1") => Part::Quarter(1),
            Some("Q2") => Part::Quarter(2),
            Some("Q3") => Part::Quarter(3),
            Some("Q4") => Part::Quarter(4),
            Some(_) => return Err(OkrError::Period),
        };
        Ok(Self { year, part })
    }

    /// The year.
    #[must_use]
    pub const fn year(self) -> u16 {
        self.year
    }

    /// The part of the year.
    #[must_use]
    pub const fn part(self) -> Part {
        self.part
    }

    /// The period in German, such as `1. Halbjahr 2027`.
    #[must_use]
    pub fn label(self) -> String {
        match self.part {
            Part::Year => format!("{}", self.year),
            Part::Half(half) => format!("{half}. Halbjahr {}", self.year),
            Part::Quarter(quarter) => format!("{quarter}. Quartal {}", self.year),
        }
    }

    /// Whether this period lies inside `other` (or is it).
    #[must_use]
    pub fn within(self, other: Self) -> bool {
        self.year == other.year
            && match (self.part, other.part) {
                (_, Part::Year) => true,
                (Part::Half(half), Part::Half(other)) => half == other,
                (Part::Quarter(quarter), Part::Half(half)) => quarter.div_ceil(2) == half,
                (Part::Quarter(quarter), Part::Quarter(other)) => quarter == other,
                _ => false,
            }
    }
}

impl fmt::Display for Period {
    /// The stored key: `2027`, `2027-H1` or `2027-Q3`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.part {
            Part::Year => write!(f, "{}", self.year),
            Part::Half(half) => write!(f, "{}-H{half}", self.year),
            Part::Quarter(quarter) => write!(f, "{}-Q{quarter}", self.year),
        }
    }
}

/// A trimmed title.
///
/// # Errors
///
/// [`OkrError::Title`].
pub fn title(text: &str) -> Result<String, OkrError> {
    let text = text.trim();
    let chars = text.chars().count();
    if chars == 0 || chars > MAX_TITLE_CHARS || text.chars().any(char::is_control) {
        return Err(OkrError::Title);
    }
    Ok(text.to_owned())
}

/// A trimmed description; line breaks are kept.
///
/// # Errors
///
/// [`OkrError::Description`].
pub fn description(text: &str) -> Result<String, OkrError> {
    let text = text.trim();
    if text.chars().count() > MAX_DESCRIPTION_CHARS
        || text.chars().any(|ch| ch.is_control() && ch != '\n' && ch != '\t')
    {
        return Err(OkrError::Description);
    }
    Ok(text.to_owned())
}

/// Checks a baseline and a target of a key result.
///
/// # Errors
///
/// [`OkrError::Value`] or [`OkrError::SameValues`].
pub fn values(baseline: f64, target: f64) -> Result<(), OkrError> {
    if !baseline.is_finite() || !target.is_finite() {
        return Err(OkrError::Value);
    }
    if (baseline - target).abs() < f64::EPSILON {
        return Err(OkrError::SameValues);
    }
    Ok(())
}

/// Largest value a key result may hold, either sign [V]: far beyond any
/// count or amount of a department, and safe in thousandths.
pub const MAX_VALUE: f64 = 1e12;

/// A value in thousandths, as stored, so equal values compare exactly.
///
/// # Errors
///
/// [`OkrError::Value`] for a value that is not finite or beyond [`MAX_VALUE`].
pub fn milli(value: f64) -> Result<i64, OkrError> {
    if !value.is_finite() || value.abs() > MAX_VALUE {
        return Err(OkrError::Value);
    }
    // At most 1e15 after scaling, far inside i64.
    #[allow(clippy::cast_possible_truncation)]
    let scaled = (value * 1000.0).round() as i64;
    Ok(scaled)
}

/// A stored value in thousandths as a number.
#[must_use]
#[allow(clippy::cast_precision_loss)]
pub fn from_milli(value: i64) -> f64 {
    value as f64 / 1000.0
}

/// How far `current` has come from `baseline` to `target`, in whole
/// percent from 0 to 100; 0 before the first check-in.
#[must_use]
pub fn progress(baseline: f64, target: f64, current: Option<f64>) -> u8 {
    let Some(current) = current.filter(|value| value.is_finite()) else {
        return 0;
    };
    let span = target - baseline;
    if span.abs() < f64::EPSILON {
        return 0;
    }
    let share = ((current - baseline) / span).clamp(0.0, 1.0);
    // Clamped to 0..=1 first, so the cast cannot truncate.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let percent = (share * 100.0).round() as u8;
    percent
}

/// Requires a count below `limit` before one more entry.
///
/// # Errors
///
/// [`OkrError::TooMany`].
pub const fn room(count: usize, limit: usize) -> Result<(), OkrError> {
    if count >= limit {
        Err(OkrError::TooMany(limit))
    } else {
        Ok(())
    }
}

/// The unit that releases the OKR of `unit`: the one directly above it;
/// `None` for the root (its strategy needs no release) and for an unknown
/// unit.
#[must_use]
pub fn approver_unit(tree: &OrgTree, unit: UnitId) -> Option<UnitId> {
    tree.path_to_root(unit).get(1).copied()
}

/// Whether an objective of `unit` in `period` may contribute to an
/// objective of `target_unit` in `target_period`: the target lies strictly
/// above and its period contains this one.
///
/// # Errors
///
/// [`OkrError::Contribution`].
pub fn may_contribute(
    tree: &OrgTree,
    unit: UnitId,
    period: Period,
    target_unit: UnitId,
    target_period: Period,
) -> Result<(), OkrError> {
    let above = target_unit != unit && tree.is_within(unit, target_unit);
    if above && period.within(target_period) {
        Ok(())
    } else {
        Err(OkrError::Contribution)
    }
}

/// Checks that `user_id` (as `actor`) may release the OKR of `unit`: the
/// unit has one above it, the actor holds `key` there (so a head of the
/// unit itself does not, STR-06), and the actor wrote none of the set.
///
/// # Errors
///
/// [`OkrError::NoRelease`], [`OkrError::NotAbove`] or [`OkrError::Writer`].
pub fn check_release(
    tree: &OrgTree,
    actor: &Actor,
    key: &str,
    unit: UnitId,
    user_id: u64,
    writers: &BTreeSet<u64>,
) -> Result<(), OkrError> {
    let above = approver_unit(tree, unit).ok_or(OkrError::NoRelease)?;
    if !actor.holds(tree, key, above) {
        return Err(OkrError::NotAbove);
    }
    if writers.contains(&user_id) {
        return Err(OkrError::Writer);
    }
    Ok(())
}

#[cfg(test)]
#[path = "rules_tests.rs"]
mod tests;
