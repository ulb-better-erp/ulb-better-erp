//! The report of a run: Markdown for the OKF page and the CI log, JSON for
//! tools, and the verdict against the thresholds.

use std::fmt::Write as _;

use serde::Serialize;

use crate::stats::Row;

/// What a run must reach to pass.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Thresholds {
    /// Highest share of failed requests (0.01 = 1 %).
    pub max_error_rate: f64,
    /// Highest p95 latency of all steps but signing in, in milliseconds.
    pub max_p95_ms: f64,
}

/// How the run was set up.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Setup {
    pub base_url: String,
    pub users: u64,
    pub ramp_up_s: f64,
    pub duration_s: f64,
    pub think_s: f64,
    pub seed: u64,
    pub run: String,
    pub areas: Vec<String>,
}

/// A finished run.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Report {
    pub setup: Setup,
    pub thresholds: Thresholds,
    /// Virtual users that signed in.
    pub signed_in: u64,
    pub steps: Vec<Row>,
    pub total: Row,
    pub login: Row,
    /// Empty when the run passed.
    pub violations: Vec<String>,
}

impl Report {
    /// Builds the report and its verdict.
    #[must_use]
    pub fn new(setup: Setup, thresholds: Thresholds, signed_in: u64, steps: Vec<Row>, total: Row, login: Row) -> Self {
        let violations = violations(&setup, &thresholds, signed_in, &total);
        Self {
            setup,
            thresholds,
            signed_in,
            steps,
            total,
            login,
            violations,
        }
    }

    #[must_use]
    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }

    /// The report as Markdown.
    #[must_use]
    pub fn markdown(&self) -> String {
        let s = &self.setup;
        let mut out = String::new();
        let _ = writeln!(out, "# Load test {}\n", s.run);
        let _ = writeln!(
            out,
            "{} virtual users against {}, ramp-up {} s, measured {} s, think time {} s (±50 %), seed {}, areas: {}.\n",
            s.users,
            s.base_url,
            s.ramp_up_s,
            s.duration_s,
            s.think_s,
            s.seed,
            s.areas.join(", ")
        );
        let _ = writeln!(out, "Signed in: {} of {}.\n", self.signed_in, s.users);
        out.push_str(&self.table());
        let t = &self.thresholds;
        let _ = write!(
            out,
            "\nThresholds: error rate ≤ {:.2} %, p95 ≤ {} ms (total, without sign-in). ",
            t.max_error_rate * 100.0,
            t.max_p95_ms
        );
        if self.passed() {
            out.push_str("**Passed.**\n");
        } else {
            out.push_str("**Failed:**\n\n");
            for violation in &self.violations {
                let _ = writeln!(out, "- {violation}");
            }
        }
        out
    }
}

impl Report {
    fn table(&self) -> String {
        let mut out = String::new();
        out.push_str(
            "| Step | Requests | Errors | Error rate | Req/s | p50 ms | p95 ms | p99 ms | max ms | Outcomes |\n",
        );
        out.push_str("|---|---:|---:|---:|---:|---:|---:|---:|---:|---|\n");
        for row in self.steps.iter().chain([&self.total, &self.login]) {
            let outcomes: Vec<String> = row
                .outcomes
                .iter()
                .map(|(key, count)| format!("{key}: {count}"))
                .collect();
            let _ = writeln!(
                out,
                "| {} | {} | {} | {:.2} % | {:.1} | {:.1} | {:.1} | {:.1} | {:.1} | {} |",
                row.step,
                row.requests,
                row.errors,
                row.error_rate * 100.0,
                row.throughput,
                row.p50_ms,
                row.p95_ms,
                row.p99_ms,
                row.max_ms,
                outcomes.join(", ")
            );
        }
        out
    }
}

fn violations(setup: &Setup, thresholds: &Thresholds, signed_in: u64, total: &Row) -> Vec<String> {
    let mut found = Vec::new();
    if signed_in < setup.users {
        found.push(format!("only {signed_in} of {} virtual users signed in", setup.users));
    }
    if total.requests == 0 {
        found.push("no request was measured".to_owned());
    }
    if total.error_rate > thresholds.max_error_rate {
        found.push(format!(
            "error rate {:.2} % > {:.2} %",
            total.error_rate * 100.0,
            thresholds.max_error_rate * 100.0
        ));
    }
    if total.p95_ms > thresholds.max_p95_ms {
        found.push(format!("p95 {:.1} ms > {} ms", total.p95_ms, thresholds.max_p95_ms));
    }
    found
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn row(step: &str, requests: u64, errors: u64, p95_ms: f64) -> Row {
        #[allow(clippy::cast_precision_loss)]
        let error_rate = if requests == 0 {
            0.0
        } else {
            errors as f64 / requests as f64
        };
        Row {
            step: step.to_owned(),
            requests,
            errors,
            error_rate,
            throughput: 12.5,
            p50_ms: 1.0,
            p95_ms,
            p99_ms: p95_ms,
            max_ms: p95_ms,
            outcomes: BTreeMap::from([("200".to_owned(), requests - errors), ("500".to_owned(), errors)]),
        }
    }

    fn setup() -> Setup {
        Setup {
            base_url: "http://127.0.0.1:8000".to_owned(),
            users: 10,
            ramp_up_s: 5.0,
            duration_s: 20.0,
            think_s: 0.5,
            seed: 1,
            run: "r1".to_owned(),
            areas: vec!["core".to_owned()],
        }
    }

    const LIMITS: Thresholds = Thresholds {
        max_error_rate: 0.01,
        max_p95_ms: 500.0,
    };

    #[test]
    fn a_run_within_the_thresholds_passes() {
        let report = Report::new(
            setup(),
            LIMITS,
            10,
            vec![row("home", 200, 2, 120.0)],
            row("total", 200, 2, 120.0),
            row("auth.login", 10, 0, 900.0),
        );
        assert!(report.passed(), "{:?}", report.violations);
        let text = report.markdown();
        assert!(
            text.contains("| home | 200 | 2 | 1.00 % | 12.5 | 1.0 | 120.0 |"),
            "{text}"
        );
        assert!(text.contains("| auth.login | 10 | 0 | 0.00 % |"), "{text}");
        assert!(text.contains("Signed in: 10 of 10."), "{text}");
        assert!(text.contains("200: 198, 500: 2"), "{text}");
        assert!(text.ends_with("**Passed.**\n"), "{text}");
        let json = serde_json::to_value(&report).expect("json");
        assert_eq!(json["total"]["requests"], 200);
        assert_eq!(json["thresholds"]["max_p95_ms"], 500.0);
    }

    // req: TKT-04.1
    #[test]
    fn every_violation_is_named() {
        let report = Report::new(
            setup(),
            LIMITS,
            7,
            vec![],
            row("total", 100, 2, 501.0),
            row("auth.login", 10, 3, 1.0),
        );
        assert_eq!(
            report.violations,
            [
                "only 7 of 10 virtual users signed in",
                "error rate 2.00 % > 1.00 %",
                "p95 501.0 ms > 500 ms"
            ]
        );
        let text = report.markdown();
        assert!(
            text.contains("**Failed:**") && text.contains("- p95 501.0 ms > 500 ms"),
            "{text}"
        );
    }

    #[test]
    fn a_run_without_requests_fails() {
        let report = Report::new(
            setup(),
            LIMITS,
            10,
            vec![],
            row("total", 0, 0, 0.0),
            row("auth.login", 0, 0, 0.0),
        );
        assert_eq!(report.violations, ["no request was measured"]);
    }
}
