//! Rules for the test selection per mutant, shared by the nightly
//! (`mutation.yml`) and the merge queue (`ci.yml`, job `mutation`).
//!
//! The queue once mutated the changed lines without the nightly's selection:
//! every mutant of the app crate ran its whole suite (about 5 minutes), and
//! an entry with 168 mutants ran all four shards into their timeout (PR 671).
//! The rules below keep every mutating job on the one selection and the
//! queue's mutation jobs within the queue's check timeout.

use std::fs;
use std::path::{Path, PathBuf};

/// The script that sets up the stand-in `cargo xtask mutant-cargo`.
const SELECT: &str = "bash .github/scripts/mutation-select.sh";
/// The script of the coverage run that the test map is made from.
const COVERAGE: &str = "bash .github/scripts/mutation-coverage.sh";

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows")
}

/// Every workflow as (file name, text); an unreadable folder is empty, and
/// the tests then fail on finding no mutating job.
fn workflows() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, fs::read_to_string(&path).unwrap_or_default())
        })
        .collect();
    found.sort();
    found
}

/// The jobs of a workflow, as (key, text) of each block under `jobs:`.
fn jobs(text: &str) -> Vec<(String, String)> {
    let mut jobs: Vec<(String, String)> = Vec::new();
    let Some((_, body)) = text.split_once("\njobs:\n") else {
        return jobs;
    };
    for line in body.lines() {
        let key = line.strip_prefix("    ").and_then(|rest| rest.strip_suffix(':'));
        match key {
            Some(key) if !key.starts_with(' ') && !key.contains(' ') => jobs.push((key.to_owned(), String::new())),
            _ => {
                if let Some((_, job)) = jobs.last_mut() {
                    job.push_str(line);
                    job.push('\n');
                }
            }
        }
    }
    jobs
}

/// The lines of a job that are not comments.
fn code(job: &str) -> String {
    let mut code = String::new();
    for line in job.lines().filter(|line| !line.trim_start().starts_with('#')) {
        code.push_str(line);
        code.push('\n');
    }
    code
}

/// Whether a job mutates: it calls cargo-mutants on mutants, not only to
/// list them or their files.
fn mutates(job: &str) -> bool {
    let job = code(job);
    let calls = job.matches("cargo mutants ").count() + job.matches("cargo-mutants mutants ").count();
    let listing = job.matches("cargo mutants --list").count();
    calls > listing
}

/// The jobs named by `needs:` (one name or a list).
fn needs(job: &str) -> Vec<String> {
    let Some(line) = job.lines().find_map(|line| line.trim().strip_prefix("needs:")) else {
        return Vec::new();
    };
    line.trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(|name| name.trim().to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// The first number after `flag`.
fn number_after(text: &str, flag: &str) -> Option<u32> {
    let (_, rest) = text.split_once(flag)?;
    let digits: String = rest
        .trim_start_matches([' ', ':'])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// What is wrong with the selection of one mutating job (comments left out),
/// given the other jobs of its workflow.
fn selection_problems(file: &str, key: &str, job: &str, all: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    if !job.contains(SELECT) {
        problems.push(format!("{file}: job {key} mutates without `{SELECT}`"));
    }
    if job.contains("cargo mutants ") {
        problems.push(format!(
            "{file}: job {key} starts `cargo mutants`, which drops the stand-in; use `cargo-mutants mutants`"
        ));
    }
    let mapped = needs(job).iter().any(|name| {
        all.iter()
            .any(|(other, text)| other == name && text.contains(COVERAGE) && text.contains("cargo xtask test-map"))
    });
    if !mapped || !job.contains("name: mutation-test-map") {
        problems.push(format!(
            "{file}: job {key} must use the test map of its own run (a needed job running `{COVERAGE}`)"
        ));
    }
    problems
}

/// Every job that mutates selects its tests the same way: it names its test
/// programs itself (`--cargo-arg=--lib`, `--cargo-arg=--test=x`), or it sets up the stand-in with
/// the one shared script, starts cargo-mutants as `cargo-mutants mutants`
/// (`cargo mutants` sets `CARGO` back to cargo and silently drops the
/// selection), and needs a job of its own run that makes the test map from
/// the shared coverage script. No workflow sets up the stand-in by itself.
#[test]
fn every_mutating_job_selects_its_tests_like_the_nightly() {
    let mut offenders = Vec::new();
    let mut selecting = Vec::new();
    for (file, text) in workflows() {
        if code(&text).contains("mutant-cargo \"$@\"") {
            offenders.push(format!("{file}: sets up the stand-in itself instead of `{SELECT}`"));
        }
        let all = jobs(&text);
        for (key, job) in &all {
            let job = code(job);
            if !mutates(&job) || job.contains(" --cargo-arg=--lib") || job.contains(" --cargo-arg=--test=") {
                continue;
            }
            selecting.push(format!("{file}:{key}"));
            offenders.extend(selection_problems(&file, key, &job, &all));
        }
    }
    for workflow in ["ci.yml:", "mutation.yml:"] {
        assert!(
            selecting.iter().any(|job| job.starts_with(workflow)),
            "{workflow} selects no tests: {selecting:?}"
        );
    }
    assert_eq!(offenders, Vec::<String>::new());
}

/// The shared script sets up everything the stand-in reads.
#[test]
fn the_select_script_sets_up_the_stand_in() {
    let script = fs::read_to_string(folder().join("../scripts/mutation-select.sh")).unwrap_or_default();
    for needed in [
        "mutant-cargo",
        "MUTANT_SOURCE_ROOT=",
        "MUTANT_TEST_MAP=",
        "MUTANT_REAL_CARGO=",
        "CARGO=",
    ] {
        assert!(script.contains(needed), "mutation-select.sh does not set {needed}");
    }
}

/// The merge queue drops an entry whose required check does not report
/// within the ruleset's `check_response_timeout_minutes`. The jobs that run
/// only in the merge group and lead to a mutating job (test map, shards) run
/// one after the other; their timeouts together leave 5 minutes of it for
/// the change detection and the gate.
#[test]
fn the_queue_mutation_fits_the_check_timeout() {
    let ruleset = fs::read_to_string(folder().join("../rulesets/main.json")).expect("ruleset");
    let check = number_after(&ruleset, "\"check_response_timeout_minutes\"").expect("check timeout");
    let mut chains = 0;
    for (file, text) in workflows() {
        if !text.contains("\n    merge_group:") {
            continue;
        }
        let all = jobs(&text);
        // The job's own condition, not one of a step.
        let queue_only = |job: &str| {
            job.lines()
                .find_map(|line| line.strip_prefix("        if: "))
                .is_some_and(|condition| condition.contains("github.event_name == 'merge_group'"))
        };
        let minutes = |key: &str, job: &str| {
            number_after(job, "timeout-minutes:").unwrap_or_else(|| panic!("{file}: job {key} sets no timeout"))
        };
        for (key, job) in &all {
            if !mutates(job) || !queue_only(job) {
                continue;
            }
            chains += 1;
            let mut total = minutes(key, job);
            let mut chain = vec![key.clone()];
            for name in needs(job) {
                if let Some((other, text)) = all.iter().find(|(other, _)| *other == name)
                    && queue_only(text)
                {
                    total += minutes(other, text);
                    chain.push(other.clone());
                }
            }
            assert!(
                total + 5 <= check,
                "{file}: jobs {chain:?} may take {total} minutes, the queue waits {check} (5 for the rest)"
            );
        }
    }
    assert!(chains > 0, "no merge queue job mutates");
}

/// The listings of a script or workflow, as (command, output file).
fn listings(text: &str) -> Vec<(String, String)> {
    code(text)
        .lines()
        .filter_map(|line| line.trim().strip_prefix("cargo mutants --list "))
        .filter_map(|line| line.split_once(" > "))
        .map(|(scope, rest)| {
            let file = rest.split_whitespace().next().unwrap_or_default();
            (scope.to_owned(), file.to_owned())
        })
        .collect()
}

/// The test map is checked against the mutants that are run (#758): each job
/// that makes a map hands it `mutants.json`, and the script that counts the
/// job's mutants in `mutants.txt` lists the same scope into it.
#[test]
fn every_test_map_is_checked_against_the_mutants_of_its_run() {
    let mut maps = 0;
    for (file, text) in workflows() {
        for (key, job) in jobs(&text) {
            let job = code(&job);
            let Some(call) = job.lines().find(|line| line.contains("cargo xtask test-map ")) else {
                continue;
            };
            maps += 1;
            assert!(
                call.ends_with(" mutants.json"),
                "{file}: job {key} makes an unchecked map"
            );
            let listed = job
                .split_whitespace()
                .filter(|word| word.starts_with(".github/scripts/"))
                .map(|script| fs::read_to_string(folder().join("../..").join(script)).unwrap_or_default())
                .flat_map(|script| listings(&script))
                .collect::<Vec<_>>();
            let scope = |output: &str| {
                listed
                    .iter()
                    .find(|(_, file)| file == output)
                    .map(|(scope, _)| scope.trim_start_matches("--json ").to_owned())
            };
            let counted = scope("mutants.txt");
            assert!(counted.is_some(), "{file}: job {key} counts no mutants");
            assert_eq!(scope("mutants.json"), counted, "{file}: job {key} checks other mutants");
        }
    }
    assert_eq!(maps, 2, "the nightly and the merge queue make a test map");
}

#[test]
fn helpers_read_needs_code_and_listing() {
    assert_eq!(needs("        needs: changes\n"), vec!["changes"]);
    assert_eq!(
        needs("        needs: [changes, mutation-map]\n"),
        vec!["changes", "mutation-map"]
    );
    assert_eq!(needs("        runs-on: ubuntu-latest\n"), Vec::<String>::new());
    assert!(mutates("run: cargo-mutants mutants --in-diff d\n"));
    assert!(!mutates("run: cargo mutants --list --in-diff d | wc -l\n"));
    assert!(!mutates("# cargo mutants --workspace\nrun: cargo test\n"));
    assert_eq!(number_after("timeout-minutes: 40\n", "timeout-minutes:"), Some(40));
    assert_eq!(
        number_after(
            "\"check_response_timeout_minutes\": 60,",
            "\"check_response_timeout_minutes\""
        ),
        Some(60)
    );
    assert_eq!(number_after("x", "timeout-minutes:"), None);
}
