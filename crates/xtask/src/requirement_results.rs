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

use std::collections::{BTreeMap, BTreeSet};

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
    collect_specs(&report, "", &mut specs);
    for (_, spec) in specs {
        let title = spec["title"].as_str().unwrap_or_default();
        let tags = spec_tags(spec);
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

/// The requirement tags of a spec: from its title and its `tags`.
fn spec_tags(spec: &Value) -> Vec<String> {
    let mut tags = script_tags(spec["title"].as_str().unwrap_or_default());
    for tag in spec["tags"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        tags.extend(script_tags(&format!("@{}", tag.trim_start_matches('@'))));
    }
    tags.sort();
    tags.dedup();
    tags
}

/// The pages and calls one end-to-end test made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sequence {
    /// File, describe titles and title: `a.spec.ts > signed in > opens`.
    pub name: String,
    /// Whether the test carries a requirement tag.
    pub tagged: bool,
    /// `GET /items/:n`, in order.
    pub steps: Vec<String>,
}

/// The request sequence of each spec of a Playwright JSON report
/// (`e2e/tests/fixtures.ts`, annotation `request-sequence`), from the first
/// of its tests (one per project) that was not skipped; the annotation is
/// read from the test and from its results.
///
/// # Errors
/// The report is no JSON.
pub fn sequences(json: &str) -> Result<Vec<Sequence>, String> {
    let report: Value = serde_json::from_str(json).map_err(|error| format!("no Playwright JSON report: {error}"))?;
    let mut specs = Vec::new();
    collect_specs(&report, "", &mut specs);
    Ok(specs
        .into_iter()
        .filter_map(|(name, spec)| {
            let test = spec["tests"]
                .as_array()?
                .iter()
                .find(|test| test["status"] != "skipped")?;
            let annotations = test["annotations"]
                .as_array()
                .into_iter()
                .chain(
                    test["results"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|result| result["annotations"].as_array()),
                )
                .flatten();
            let sequence = annotations
                .filter(|annotation| annotation["type"] == "request-sequence")
                .find_map(|annotation| annotation["description"].as_str())?;
            Some(Sequence {
                name,
                tagged: !spec_tags(spec).is_empty(),
                steps: sequence
                    .split(" > ")
                    .filter(|step| !step.is_empty())
                    .map(str::to_owned)
                    .collect(),
            })
        })
        .collect())
}

/// Warnings: a tagged test and another test that make (nearly) the same
/// pages and calls, so one may be a test written twice because its tag was
/// missing (owner 2026-12-18: "kriegt man das irgendwie raus, dass zwei
/// tests dasselbe testen?"). Two untagged tests (the walks over every page)
/// are no candidates. Nearly the same: at least [`MIN_STEPS`] steps each and
/// nine tenths of their step pairs (bigrams) shared. Candidates only; the
/// nightly review reads both tests and merges them or adds the missing tag.
#[must_use]
pub fn duplicates(sequences: &[Sequence]) -> Vec<String> {
    // By name: the same test in the N and the V3 report counts once.
    let mut tests: BTreeMap<&str, (bool, Bigrams<'_>)> = BTreeMap::new();
    for sequence in sequences.iter().filter(|sequence| sequence.steps.len() >= MIN_STEPS) {
        tests.entry(sequence.name.as_str()).or_insert_with(|| {
            let bigrams = sequence
                .steps
                .windows(2)
                .map(|pair| (pair[0].as_str(), pair[1].as_str()))
                .collect();
            (sequence.tagged, bigrams)
        });
    }
    let tests: Vec<_> = tests.into_iter().collect();
    let mut warnings = Vec::new();
    for (index, (first, (first_tagged, a))) in tests.iter().enumerate() {
        for (second, (second_tagged, b)) in &tests[index + 1..] {
            let shared = a.intersection(b).count();
            let all = a.union(b).count();
            if (*first_tagged || *second_tagged) && shared * 10 >= all * 9 {
                warnings.push(format!(
                    "possible duplicate tests, same pages and calls: {first} and {second}"
                ));
            }
        }
    }
    warnings
}

/// The pairs of consecutive steps of a sequence.
type Bigrams<'a> = BTreeSet<(&'a str, &'a str)>;

/// Fewer steps say too little to call two tests the same.
pub const MIN_STEPS: usize = 4;

/// The specs of a Playwright report through nested suites, each with its
/// name: the titles of its suites (file, describes) and its own, joined by
/// ` > `.
fn collect_specs<'a>(suite: &'a Value, path: &str, specs: &mut Vec<(String, &'a Value)>) {
    let title = suite["title"].as_str().unwrap_or_default();
    let path = [path, title]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" > ");
    for spec in suite["specs"].as_array().into_iter().flatten() {
        let title = spec["title"].as_str().unwrap_or_default();
        specs.push((format!("{path} > {title}"), spec));
    }
    for inner in suite["suites"].as_array().into_iter().flatten() {
        collect_specs(inner, &path, specs);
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
