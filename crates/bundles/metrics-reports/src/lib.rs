//! Bundle `metrics-reports` (#106, first slice #107; KPI-01, KPI-02): the
//! framework-free part of the metrics of a service
//! (`okf/architecture/metrics-reports.md`).
//!
//! * [`dora`]: the four DORA keys of a service from its production
//!   deployments and incidents in a window, and how each reads as a plain
//!   sentence (a cadence, a span), so the page and MCP say the same.
//! * [`gitlab`]: the requests to GitLab that bring those deployments, the
//!   merge requests each one shipped and the incidents, through the
//!   transport of the bundle `gitlab-sync`.
//! * [`grafana`]: availability and response time of a service from the
//!   operator's queries through Grafana's API (KPI-03).
//!
//! The application's glue (`app::bundles::metrics_reports`) decides which
//! projects make up a service, stores what GitLab answered and who sees it.

pub mod dora;
pub mod gitlab;
pub mod grafana;
pub mod reports;

/// Replays recorded GitLab answers in the tests.
#[cfg(test)]
#[path = "recorded_tests.rs"]
mod recorded;

/// The bundle's key, as registered and switched.
pub const KEY: &str = "metrics-reports";

/// Days the metrics look back: a quarter, as GitLab's own DORA charts do
/// by default [V].
pub const WINDOW_DAYS: i64 = 90;

/// Milliseconds of one day.
pub const DAY_MS: i64 = 86_400_000;

/// Days of deliveries the platform keeps: a year and a month, enough for
/// the yearly report (KPI-04) [V]. Older rows are deleted at each read.
pub const KEEP_DAYS: i64 = 400;

/// `millis` (since the epoch) as GitLab's API takes a time,
/// `2026-12-15T17:00:00Z` (whole seconds, UTC).
#[must_use]
pub fn iso8601(millis: i64) -> String {
    let seconds = millis.div_euclid(1000);
    let (days, rest) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use ulb_bundle_gitlab_sync::items::millis;

    use super::*;

    #[test]
    fn a_time_is_written_as_gitlab_reads_it_and_back() {
        assert_eq!(iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso8601(-1), "1969-12-31T23:59:59Z");
        for stamp in [
            "2026-12-15T17:04:09Z",
            "2000-02-29T23:59:59Z",
            "2100-03-01T00:00:00Z",
            "1999-12-31T12:30:00Z",
        ] {
            assert_eq!(iso8601(millis(stamp).unwrap()), stamp);
        }
        assert_eq!(
            iso8601(millis("2026-01-01T00:00:00.999Z").unwrap()),
            "2026-01-01T00:00:00Z"
        );
    }
}
