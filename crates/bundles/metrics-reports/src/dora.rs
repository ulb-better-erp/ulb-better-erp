//! The four DORA keys of one service (KPI-01), computed the way GitLab
//! defines them for its own DORA charts, so the numbers match what a team
//! sees there:
//!
//! * **Deployment frequency:** successful deployments to production that
//!   finished in the window.
//! * **Lead time for changes:** for every merge request such a deployment
//!   shipped, the time from its merge to the deployment; the median.
//! * **Change failure rate:** incidents opened in the window per deployment
//!   in the window, in percent (at most 100).
//! * **Time to restore service:** for every incident closed in the window,
//!   the time it was open; the median.
//!
//! Each value comes with the count it rests on, and reads as a plain
//! sentence: a deployment frequency as a [`Cadence`], a duration as a
//! [`Span`]. A key without data is `None`, never zero: "no incident" and
//! "no deployment to compare with" are different statements.

use serde::Serialize;

use crate::{DAY_MS, WINDOW_DAYS};

/// Weeks of the bar chart beside the deployment frequency.
pub const WEEKS: usize = 13;

/// One successful deployment to production.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployment {
    /// When it finished, in milliseconds since the epoch.
    pub finished_at: i64,
    /// When each merge request it shipped was merged (milliseconds); a
    /// merge request without a merge time is left out.
    pub merged_at: Vec<i64>,
}

/// One incident of a project of the service.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Incident {
    /// When it was opened (milliseconds).
    pub opened_at: i64,
    /// When it was closed, if it is.
    pub closed_at: Option<i64>,
}

/// How often something happens, as a sentence says it: "daily" from one
/// per day on, else per week from one per week on, else per month from
/// one per month on, else "rarely". The number is rounded and at least 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "unit", content = "count", rename_all = "snake_case")]
pub enum Cadence {
    /// About `n` times a day.
    PerDay(u32),
    /// About `n` times a week.
    PerWeek(u32),
    /// About `n` times a month.
    PerMonth(u32),
    /// Less than once a month, or never.
    Rarely,
}

impl Cadence {
    /// The cadence of `count` events in `days` days.
    #[must_use]
    pub fn of(count: usize, days: i64) -> Self {
        let days = days.max(1);
        let count = i64::try_from(count).unwrap_or(i64::MAX);
        let rounded = |per: i64| u32::try_from(((count * per * 2 + days) / (days * 2)).max(1)).unwrap_or(u32::MAX);
        if count >= days {
            Self::PerDay(rounded(1))
        } else if count * 7 >= days {
            Self::PerWeek(rounded(7))
        } else if count * 30 >= days {
            Self::PerMonth(rounded(30))
        } else {
            Self::Rarely
        }
    }
}

/// A duration as a sentence says it: minutes below an hour, hours (one
/// decimal, in tenths) below two days, days (in tenths) from then on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "unit", content = "value", rename_all = "snake_case")]
pub enum Span {
    /// Whole minutes, at least 0.
    Minutes(u32),
    /// Hours in tenths: `25` is 2.5 hours.
    HoursTenths(u32),
    /// Days in tenths: `35` is 3.5 days.
    DaysTenths(u32),
}

impl Span {
    /// The span of `millis` milliseconds; a negative one counts as 0.
    #[must_use]
    pub fn of(millis: i64) -> Self {
        let millis = millis.max(0);
        let tenths = |unit: i64| u32::try_from((millis * 10 + unit / 2) / unit).unwrap_or(u32::MAX);
        if millis < 3_600_000 {
            Self::Minutes(u32::try_from((millis + 30_000) / 60_000).unwrap_or(u32::MAX))
        } else if millis < 2 * DAY_MS {
            Self::HoursTenths(tenths(3_600_000))
        } else {
            Self::DaysTenths(tenths(DAY_MS))
        }
    }
}

/// A median duration and the number of durations it is the median of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Median {
    /// The median in milliseconds (the lower middle one of an even count).
    pub millis: i64,
    /// As a sentence says it.
    pub span: Span,
    /// How many durations it rests on.
    pub count: usize,
}

impl Median {
    fn of(mut durations: Vec<i64>) -> Option<Self> {
        if durations.is_empty() {
            return None;
        }
        durations.sort_unstable();
        let millis = durations[(durations.len() - 1) / 2].max(0);
        Some(Self {
            millis,
            span: Span::of(millis),
            count: durations.len(),
        })
    }
}

/// The change failure rate and what it rests on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FailureRate {
    /// Percent, rounded, at most 100.
    pub percent: u32,
    /// Incidents opened in the window.
    pub incidents: usize,
    /// Deployments in the window.
    pub deployments: usize,
}

/// The deployment frequency and what it rests on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Frequency {
    /// Deployments in the window.
    pub deployments: usize,
    /// As a sentence says it.
    pub cadence: Cadence,
    /// Deployments per week, the oldest week first, the last one ending
    /// at the end of the window.
    pub weekly: Vec<usize>,
}

/// The four keys of one service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Dora {
    /// Days looked back.
    pub window_days: i64,
    /// Deployment frequency.
    pub frequency: Frequency,
    /// Lead time for changes, `None` without a shipped merge request.
    pub lead_time: Option<Median>,
    /// Change failure rate, `None` without a deployment.
    pub change_failure: Option<FailureRate>,
    /// Time to restore service, `None` without a closed incident.
    pub time_to_restore: Option<Median>,
}

/// Whether `at` lies in the window that ends at `now`: after its start,
/// not after `now`.
fn within(at: i64, now: i64) -> bool {
    at > now - WINDOW_DAYS * DAY_MS && at <= now
}

/// The four keys at `now` (milliseconds) from all deployments and
/// incidents known; those outside the window are ignored.
#[must_use]
pub fn compute(now: i64, deployments: &[Deployment], incidents: &[Incident]) -> Dora {
    let shipped: Vec<&Deployment> = deployments.iter().filter(|d| within(d.finished_at, now)).collect();
    let mut weekly = vec![0; WEEKS];
    for deployment in &shipped {
        let age = (now - deployment.finished_at) / (7 * DAY_MS);
        if let Some(index) = usize::try_from(age).ok().filter(|age| *age < WEEKS) {
            weekly[WEEKS - 1 - index] += 1;
        }
    }
    let lead_times = shipped
        .iter()
        .flat_map(|deployment| {
            deployment
                .merged_at
                .iter()
                .map(|merged| deployment.finished_at - merged)
        })
        .collect();
    let opened = incidents
        .iter()
        .filter(|incident| within(incident.opened_at, now))
        .count();
    let restores = incidents
        .iter()
        .filter_map(|incident| {
            incident
                .closed_at
                .filter(|closed| within(*closed, now))
                .map(|closed| closed - incident.opened_at)
        })
        .collect();
    let change_failure = (!shipped.is_empty()).then(|| FailureRate {
        percent: u32::try_from(((opened * 200 + shipped.len()) / (shipped.len() * 2)).min(100)).unwrap_or(100),
        incidents: opened,
        deployments: shipped.len(),
    });
    Dora {
        window_days: WINDOW_DAYS,
        frequency: Frequency {
            deployments: shipped.len(),
            cadence: Cadence::of(shipped.len(), WINDOW_DAYS),
            weekly,
        },
        lead_time: Median::of(lead_times),
        change_failure,
        time_to_restore: Median::of(restores),
    }
}

#[cfg(test)]
#[path = "dora_tests.rs"]
mod tests;
