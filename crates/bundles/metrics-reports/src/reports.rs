//! Reports of the metrics (#108; KPI-02, KPI-04, KPI-05): the head of a
//! unit releases a report of its services for a half year or a year; the
//! levels above see it only after that release, at their own rhythm.
//!
//! * **Rhythm (KPI-04):** the head sees the metrics at any time (the live
//!   page) and every report of the unit; the unit directly above (the
//!   division) sees the released half-year and yearly reports; units
//!   further up (the directorate) see only released yearly reports
//!   ([`Level`], [`Level::sees`]).
//! * **Release (KPI-05):** only a holder of the release key granted on the
//!   unit itself, the role of its head: a grant on a unit above covers the
//!   unit for everything else but not for this ([`may_release`]), so
//!   nobody above can force a release.

use std::fmt;

use ulb_core::org::roles::Actor;
use ulb_core::org::{OrgTree, UnitId};

/// Earliest and latest year a report may name.
const YEARS: std::ops::RangeInclusive<u16> = 2000..=2100;

/// The period of a report: a half year or a year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Period {
    year: u16,
    /// 1 or 2 for a half, `None` for the year.
    half: Option<u8>,
}

/// Why a report is refused, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ReportError {
    /// Not `2027`, `2027-H1` or `2027-H2`.
    #[error("Zeitraum wie 2027, 2027-H1 oder 2027-H2 angeben.")]
    Period,
    /// The period has not begun.
    #[error("Ein Bericht deckt nur einen begonnenen Zeitraum ab.")]
    Future,
    /// Not the head of the unit (KPI-05).
    #[error("Freigeben darf nur die Leitung der Einheit selbst.")]
    NotHead,
}

impl Period {
    /// Reads `2027`, `2027-H1` or `2027-H2`.
    ///
    /// # Errors
    ///
    /// [`ReportError::Period`].
    pub fn parse(text: &str) -> Result<Self, ReportError> {
        let (year, half) = match text.split_once('-') {
            None => (text, None),
            Some((year, "H1")) => (year, Some(1)),
            Some((year, "H2")) => (year, Some(2)),
            Some(_) => return Err(ReportError::Period),
        };
        if year.len() != 4 || !year.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(ReportError::Period);
        }
        let year: u16 = year.parse().map_err(|_| ReportError::Period)?;
        if !YEARS.contains(&year) {
            return Err(ReportError::Period);
        }
        Ok(Self { year, half })
    }

    /// Whether it is a whole year.
    #[must_use]
    pub const fn is_year(self) -> bool {
        self.half.is_none()
    }

    /// Whether the period has begun in `year`, `month` (1 to 12).
    #[must_use]
    pub fn begun(self, year: u16, month: u8) -> bool {
        let first_month = if self.half == Some(2) { 7 } else { 1 };
        (self.year, first_month) <= (year, month)
    }

    /// The period in German, such as `1. Halbjahr 2027`.
    #[must_use]
    pub fn label(self) -> String {
        match self.half {
            None => format!("Jahr {}", self.year),
            Some(half) => format!("{half}. Halbjahr {}", self.year),
        }
    }

    /// The periods a page offers at `year`, `month`: the year and its
    /// begun halves, then the year before with its halves, newest first.
    #[must_use]
    pub fn recent(year: u16, month: u8) -> Vec<Self> {
        let mut periods = Vec::new();
        for year_of in [year, year.saturating_sub(1)] {
            for half in [Some(2), Some(1), None] {
                let period = Self { year: year_of, half };
                if YEARS.contains(&year_of) && period.begun(year, month) {
                    periods.push(period);
                }
            }
        }
        periods
    }
}

impl fmt::Display for Period {
    /// The stored key: `2027`, `2027-H1` or `2027-H2`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.half {
            None => write!(f, "{}", self.year),
            Some(half) => write!(f, "{}-H{half}", self.year),
        }
    }
}

/// How a viewer stands to the unit of a report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    /// The head of the unit: every report.
    Head,
    /// The unit directly above (the division): released half years and years.
    Above,
    /// Further up (the directorate): released years only.
    Top,
}

impl Level {
    /// The viewer's level for `unit` by the nearest grant of `key` that
    /// covers it; `None` without one.
    #[must_use]
    pub fn of(tree: &OrgTree, actor: &Actor, key: &str, unit: UnitId) -> Option<Self> {
        if !actor.holds(tree, key, unit) {
            return None;
        }
        let path = tree.path_to_root(unit);
        let nearest = actor
            .grants
            .iter()
            .filter(|grant| grant.permissions.contains(key))
            .filter_map(|grant| path.iter().position(|step| *step == grant.scope))
            .min()?;
        Some(match nearest {
            0 => Self::Head,
            1 => Self::Above,
            _ => Self::Top,
        })
    }

    /// Whether this level sees a report of `period`, released or not.
    #[must_use]
    pub fn sees(self, period: Period, released: bool) -> bool {
        match self {
            Self::Head => true,
            Self::Above => released,
            Self::Top => released && period.is_year(),
        }
    }

    /// Whether this level is told about a report not yet released ("noch
    /// nicht freigegeben"): the head and the unit directly above.
    #[must_use]
    pub fn sees_pending(self, period: Period) -> bool {
        match self {
            Self::Head | Self::Above => true,
            Self::Top => period.is_year(),
        }
    }
}

/// Whether `actor` may release a report of `unit`: a grant of `key` on
/// the unit itself, reached as a member (KPI-05). A grant on a unit above
/// does not count.
#[must_use]
pub fn may_release(tree: &OrgTree, actor: &Actor, key: &str, unit: UnitId) -> bool {
    actor.holds(tree, key, unit)
        && actor
            .grants
            .iter()
            .any(|grant| grant.scope == unit && grant.permissions.contains(key))
}

/// Checks [`may_release`] and that the period has begun.
///
/// # Errors
///
/// [`ReportError::NotHead`] or [`ReportError::Future`].
pub fn check_release(
    tree: &OrgTree,
    actor: &Actor,
    key: &str,
    unit: UnitId,
    period: Period,
    today: (u16, u8),
) -> Result<(), ReportError> {
    if !may_release(tree, actor, key, unit) {
        return Err(ReportError::NotHead);
    }
    if !period.begun(today.0, today.1) {
        return Err(ReportError::Future);
    }
    Ok(())
}

#[cfg(test)]
#[path = "reports_tests.rs"]
mod tests;
