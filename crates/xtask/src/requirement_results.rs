//! Only a test that ran green proves its criterion (owner 2026-12-18:
//! "die tests müssen ja grün oder rot sein"; tags instead of comment
//! markers, read from the result report of the run).
//!
//! `crate::requirement_tests` reads the sources: every `test` row has a
//! tagged test. This check reads the reports of the CI run: the Playwright
//! JSON report (`suites` of `specs` with `tags` and `tests` of `status`)
//! and the libtest output of the Rust tests (`test path::name_req_wi_07_1 ...
//! ok`). A `test` row passes when at least one tagged test of it ran green
//! and none ran red; a skipped or ignored test proves nothing.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::requirement_tests::{Row, rust_tag, script_tags};

/// How the tagged tests of one criterion ran.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Runs {
    /// Tests that ran green.
    pub green: usize,
    /// Tests that ran red, by their name.
    pub red: Vec<String>,
}

/// The runs per criterion of the Playwright JSON report `json`.
/// A spec (one test per project) is red when one of its tests ran
/// unexpectedly, green when none did and one ran as expected or passed on a
/// retry (`flaky`): a test skipped in one project on purpose (desktop only)
/// leaves the others; a spec skipped everywhere does not count.
///
/// # Errors
/// The report is no JSON.
pub fn playwright(json: &str, runs: &mut BTreeMap<String, Runs>) -> Result<(), String> {
    let report: Value = serde_json::from_str(json).map_err(|error| format!("no Playwright JSON report: {error}"))?;
    let mut specs = Vec::new();
    collect_specs(&report, &mut specs);
    for spec in specs {
        let title = spec["title"].as_str().unwrap_or_default();
        let mut tags = script_tags(title);
        for tag in spec["tags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            tags.extend(script_tags(&format!("@{}", tag.trim_start_matches('@'))));
        }
        tags.sort();
        tags.dedup();
        let statuses: Vec<&str> = spec["tests"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|test| test["status"].as_str().unwrap_or_default())
            .collect();
        let red = statuses.contains(&"unexpected");
        let green = statuses.iter().any(|status| ["expected", "flaky"].contains(status));
        // One tag per test (each aspect its own test): with several, also
        // through a tagged `describe`, the test proves none of them.
        let several = tags.len() > 1;
        for tag in &tags {
            let entry = runs.entry(tag.clone()).or_default();
            if several {
                entry
                    .red
                    .push(format!("{title} (carries {}, one tag per test)", tags.join(", ")));
            } else if red {
                entry.red.push(title.to_owned());
            } else if green {
                entry.green += 1;
            }
        }
    }
    Ok(())
}

/// The specs of a Playwright report, through nested suites.
fn collect_specs<'a>(suite: &'a Value, specs: &mut Vec<&'a Value>) {
    specs.extend(suite["specs"].as_array().into_iter().flatten());
    for inner in suite["suites"].as_array().into_iter().flatten() {
        collect_specs(inner, specs);
    }
}

/// The runs per criterion of libtest output `log`: lines
/// `test path::name_req_wi_07_1 ... ok` (green) or `... FAILED` (red);
/// `ignored` does not count.
pub fn libtest(log: &str, runs: &mut BTreeMap<String, Runs>) {
    for line in log.lines() {
        let Some((path, result)) = line.strip_prefix("test ").and_then(|rest| rest.split_once(" ... ")) else {
            continue;
        };
        let name = path.rsplit("::").next().unwrap_or(path);
        let Some(tag) = rust_tag(name) else {
            continue;
        };
        let entry = runs.entry(tag).or_default();
        match result.trim() {
            "ok" => entry.green += 1,
            "FAILED" => entry.red.push(path.to_owned()),
            _ => {}
        }
    }
}

/// Problems of the release rows `rows` against the runs: a `test` row
/// without a green run of a test tagged with its current fingerprint, and
/// every red run of a tagged test.
#[must_use]
pub fn check(rows: &[Row], runs: &BTreeMap<String, Runs>) -> Vec<String> {
    let mut problems: Vec<String> = runs
        .iter()
        .flat_map(|(tag, runs)| {
            runs.red
                .iter()
                .map(move |test| format!("{test}: the test of {tag} ran red"))
        })
        .collect();
    problems.extend(
        rows.iter()
            .filter(|row| row.in_release && row.marked_test)
            .filter(|row| {
                runs.get(&format!("{}:{}", row.id, row.fingerprint))
                    .is_none_or(|runs| runs.green == 0)
            })
            .map(|row| format!("{}: {} is marked test, but no test of it ran green", row.page, row.id)),
    );
    problems
}

#[cfg(test)]
#[path = "requirement_results_tests.rs"]
mod tests;
