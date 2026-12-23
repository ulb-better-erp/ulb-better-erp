//! `cargo xtask mutation-gate`: per-file floors of the mutation score from a
//! cargo-mutants report (`mutants.out/outcomes.json`).
//!
//! Score of a file = caught / (caught + missed + timeout); unviable mutants
//! do not count. A file without a line in `mutation-floors.txt` must reach
//! [`DEFAULT_FLOOR`]. Floors are raised from a full CI report, never lowered
//! by hand (`okf/ops/ci.md`).

pub mod covered;
pub mod select;
pub mod shards;

use std::collections::BTreeMap;

use serde_json::Value;

/// Floor of a file that has no line in the floors file, in percent.
pub const DEFAULT_FLOOR: f64 = 80.0;

/// Total score of a run below which it fails, in percent (the `break`
/// threshold of the reference project).
pub const BREAK_TOTAL: f64 = 80.0;

/// Caught and counted mutants of one file.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Tally {
    /// Mutants the tests caught.
    pub caught: u32,
    /// Mutants that count: caught, missed and timed out.
    pub counted: u32,
}

impl Tally {
    /// Score in percent; a file without counted mutants scores 100.
    #[must_use]
    pub fn score(self) -> f64 {
        if self.counted == 0 {
            100.0
        } else {
            f64::from(self.caught) * 100.0 / f64::from(self.counted)
        }
    }
}

/// Tallies the outcomes of a cargo-mutants report per file.
///
/// # Errors
///
/// Fails when the report has no `outcomes` list.
pub fn tally(report: &Value) -> Result<BTreeMap<String, Tally>, String> {
    let outcomes = report["outcomes"].as_array().ok_or("report has no `outcomes` list")?;
    let mut files: BTreeMap<String, Tally> = BTreeMap::new();
    for outcome in outcomes {
        let Some(file) = outcome["scenario"]["Mutant"]["file"].as_str() else {
            continue; // the baseline scenario
        };
        let entry = files.entry(file.to_owned()).or_default();
        match outcome["summary"].as_str() {
            Some("CaughtMutant") => {
                entry.caught += 1;
                entry.counted += 1;
            }
            Some("MissedMutant" | "Timeout") => entry.counted += 1,
            _ => {}
        }
    }
    Ok(files)
}

/// Adds the tallies of several shard reports into one.
#[must_use]
pub fn merge(parts: Vec<BTreeMap<String, Tally>>) -> BTreeMap<String, Tally> {
    let mut all: BTreeMap<String, Tally> = BTreeMap::new();
    for part in parts {
        for (file, tally) in part {
            let entry = all.entry(file).or_default();
            entry.caught += tally.caught;
            entry.counted += tally.counted;
        }
    }
    all
}

/// The total of all files, or a failure line when it is below [`BREAK_TOTAL`].
#[must_use]
pub fn check_total(files: &BTreeMap<String, Tally>) -> Option<String> {
    let total = files.values().fold(Tally::default(), |sum, tally| Tally {
        caught: sum.caught + tally.caught,
        counted: sum.counted + tally.counted,
    });
    let score = total.score();
    (score < BREAK_TOTAL).then(|| {
        format!(
            "total: {score:.1} % ({} of {}) is below the break threshold {BREAK_TOTAL:.1} %",
            total.caught, total.counted
        )
    })
}

/// Reads `mutation-floors.txt`: `<path> <percent>` per line, `#` comments.
///
/// # Errors
///
/// Fails on a line that is not `<path> <number>`.
pub fn parse_floors(text: &str) -> Result<BTreeMap<String, f64>, String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (path, value) = line
                .split_once(char::is_whitespace)
                .ok_or_else(|| format!("`{line}`: expected `<path> <percent>`"))?;
            let floor = value
                .trim()
                .parse::<f64>()
                .map_err(|_| format!("`{line}`: `{}` is not a number", value.trim()))?;
            Ok((path.to_owned(), floor))
        })
        .collect()
}

/// Compares the tallies with the floors; returns one line per failing file.
#[must_use]
pub fn check(files: &BTreeMap<String, Tally>, floors: &BTreeMap<String, f64>) -> Vec<String> {
    files
        .iter()
        .filter_map(|(path, tally)| {
            let floor = floors.get(path).copied().unwrap_or(DEFAULT_FLOOR);
            let score = tally.score();
            (score < floor).then(|| {
                format!(
                    "{path}: {score:.1} % ({} of {}) is below the floor {floor:.1} %",
                    tally.caught, tally.counted
                )
            })
        })
        .collect()
}

/// Share of a mutation job's `timeout-minutes` that one shard report may use.
///
/// Found 2026-12-10 (#304): the shards were sliced (cargo-mutants' default),
/// so the slow app crate filled shards 0 to 2; shard 0 took 116 of its 120
/// minutes one night and was cancelled the next, before the gate. A report
/// above this share fails the gate while the run is still green, so a growing
/// shard is found a night before it is cut off.
pub const SHARD_BUDGET_SHARE: f64 = 0.75;

/// Seconds one shard report spent: the sum of every phase of every scenario
/// (baseline included).
///
/// # Errors
///
/// Fails when the report has no `outcomes` list.
pub fn seconds(report: &Value) -> Result<f64, String> {
    let outcomes = report["outcomes"].as_array().ok_or("report has no `outcomes` list")?;
    Ok(outcomes
        .iter()
        .filter_map(|outcome| outcome["phase_results"].as_array())
        .flatten()
        .filter_map(|phase| phase["duration"].as_f64())
        .sum())
}

/// A failure line when a shard used more than [`SHARD_BUDGET_SHARE`] of its
/// job's timeout.
#[must_use]
pub fn check_budget(report: &str, seconds: f64, timeout_minutes: u32) -> Option<String> {
    let budget = f64::from(timeout_minutes) * 60.0 * SHARD_BUDGET_SHARE;
    (seconds > budget).then(|| {
        format!(
            "{report}: the shard ran {:.0} minutes, more than {:.0} % of its {timeout_minutes}-minute timeout; \
             add shards in mutation.yml before it is cancelled",
            seconds / 60.0,
            SHARD_BUDGET_SHARE * 100.0
        )
    })
}

/// Whether a cargo-mutants exit code lets a shard pass: the mutants it
/// tested are judged by the gate on the merged report, not by the exit code.
///
/// Found 2026-12-09 (#234): cargo-mutants exits with 2 for missed mutants
/// and with 3 for timeouts, and the shards accepted only 2, so a shard with
/// one timeout failed the nightly run before the gate. Timeouts count
/// against the floors in [`Tally`] like missed mutants.
///
/// # Errors
/// 1 (usage), 4 (the unmutated tree fails its tests) and any other code:
/// the run tested nothing a gate could judge.
pub fn shard_exit(code: i32) -> Result<(), String> {
    match code {
        0 | 2 | 3 => Ok(()),
        1 => Err("cargo-mutants exited with 1: bad arguments or configuration".to_owned()),
        4 => Err("cargo-mutants exited with 4: the unmutated tree fails its tests".to_owned()),
        other => Err(format!("cargo-mutants exited with {other}")),
    }
}

/// The exit code of a merge queue run on the changed lines
/// (okf/ops/way-of-working.md): a missed mutant (2) fails it, a timeout (3)
/// does not, since a slow runner says nothing about the test.
pub fn queue_exit(code: i32) -> Result<(), String> {
    match code {
        2 => Err("a mutant on a changed line was missed (MISSED lines above, mutants.out/missed.txt)".to_owned()),
        other => shard_exit(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_queue_fails_on_a_missed_mutant_only() {
        for code in [0, 3] {
            assert_eq!(queue_exit(code), Ok(()), "{code}");
        }
        assert!(queue_exit(2).unwrap_err().contains("missed"));
        assert!(queue_exit(4).unwrap_err().contains("unmutated"));
    }

    #[test]
    fn missed_and_timeouts_pass_a_shard_other_exits_fail_it() {
        for code in [0, 2, 3] {
            assert_eq!(shard_exit(code), Ok(()), "{code}");
        }
        assert!(shard_exit(1).unwrap_err().contains("arguments"));
        assert!(shard_exit(4).unwrap_err().contains("unmutated"));
        assert_eq!(shard_exit(70), Err("cargo-mutants exited with 70".to_owned()));
    }

    fn outcome(file: &str, summary: &str) -> Value {
        json!({"scenario": {"Mutant": {"file": file}}, "summary": summary})
    }

    #[test]
    fn tally_counts_per_file_and_ignores_baseline_and_unviable() {
        let report = json!({"outcomes": [
            {"scenario": "Baseline", "summary": "Success"},
            outcome("a.rs", "CaughtMutant"),
            outcome("a.rs", "MissedMutant"),
            outcome("a.rs", "Timeout"),
            outcome("a.rs", "Unviable"),
            outcome("b.rs", "CaughtMutant"),
        ]});
        let files = tally(&report).unwrap();
        assert_eq!(files["a.rs"], Tally { caught: 1, counted: 3 });
        assert_eq!(files["b.rs"], Tally { caught: 1, counted: 1 });
        assert_eq!(files.len(), 2);
    }

    #[test]
    fn tally_rejects_a_report_without_outcomes() {
        assert!(tally(&json!({})).is_err());
    }

    #[test]
    fn score_is_a_percentage() {
        assert!((Tally { caught: 4, counted: 5 }.score() - 80.0).abs() < f64::EPSILON);
        assert!((Tally::default().score() - 100.0).abs() < f64::EPSILON);
    }

    #[test]
    fn floors_parse_with_comments_and_blank_lines() {
        let floors = parse_floors("# comment\n\ncrates/core/src/bundle.rs 92.5\n").unwrap();
        assert_eq!(floors.get("crates/core/src/bundle.rs"), Some(&92.5));
        assert_eq!(floors.len(), 1);
        assert!(parse_floors("lonely").is_err());
        assert!(parse_floors("a.rs high").is_err());
    }

    #[test]
    fn check_uses_listed_floor_or_default() {
        let files = BTreeMap::from([
            ("low.rs".to_owned(), Tally { caught: 3, counted: 4 }),
            ("edge.rs".to_owned(), Tally { caught: 4, counted: 5 }),
            ("listed.rs".to_owned(), Tally { caught: 9, counted: 10 }),
        ]);
        let floors = BTreeMap::from([("listed.rs".to_owned(), 95.0)]);
        assert_eq!(
            check(&files, &floors),
            vec![
                "listed.rs: 90.0 % (9 of 10) is below the floor 95.0 %",
                "low.rs: 75.0 % (3 of 4) is below the floor 80.0 %",
            ]
        );
    }

    fn tally_of(caught: u32, counted: u32) -> Tally {
        Tally { caught, counted }
    }

    #[test]
    fn merge_adds_the_shards() {
        let a: BTreeMap<String, Tally> = [("x.rs".to_owned(), tally_of(1, 2))].into_iter().collect();
        let b: BTreeMap<String, Tally> = [("x.rs".to_owned(), tally_of(2, 3)), ("y.rs".to_owned(), tally_of(0, 1))]
            .into_iter()
            .collect();
        let all = merge(vec![a, b]);
        assert_eq!(all["x.rs"], tally_of(3, 5));
        assert_eq!(all["y.rs"], tally_of(0, 1));
    }

    #[test]
    fn total_breaks_below_eighty() {
        let pass: BTreeMap<String, Tally> = [("a".to_owned(), tally_of(4, 5)), ("b".to_owned(), tally_of(4, 5))]
            .into_iter()
            .collect();
        assert_eq!(check_total(&pass), None);
        let fail: BTreeMap<String, Tally> = [("a".to_owned(), tally_of(4, 5)), ("b".to_owned(), tally_of(3, 5))]
            .into_iter()
            .collect();
        assert_eq!(
            check_total(&fail),
            Some("total: 70.0 % (7 of 10) is below the break threshold 80.0 %".to_owned())
        );
        assert_eq!(check_total(&BTreeMap::new()), None);
    }

    #[test]
    fn seconds_add_every_phase_of_every_scenario() {
        let report = json!({"outcomes": [
            {"scenario": "Baseline", "phase_results": [{"duration": 100.0}, {"duration": 50.5}]},
            {"scenario": {"Mutant": {}}, "phase_results": [{"duration": 10.0}]},
            {"scenario": {"Mutant": {}}},
        ]});
        assert!((seconds(&report).unwrap() - 160.5).abs() < f64::EPSILON);
        assert!(seconds(&json!({})).is_err());
    }

    #[test]
    fn a_shard_above_three_quarters_of_its_timeout_fails() {
        // 120 minutes: the budget is 90 minutes = 5400 seconds.
        assert_eq!(check_budget("r", 5400.0, 120), None);
        assert_eq!(
            check_budget("r", 5401.0, 120),
            Some(
                "r: the shard ran 90 minutes, more than 75 % of its 120-minute timeout; \
                 add shards in mutation.yml before it is cancelled"
                    .to_owned()
            )
        );
    }
}
