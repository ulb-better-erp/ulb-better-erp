//! The merge queue's coverage run for the test map (ci.yml, job
//! mutation-map) grew with the test suite until it ran into the job's
//! timeout: on 2026-12-20 every queue entry was cancelled (#667). Nothing
//! had warned, because a run 30 seconds below the timeout is green. The
//! nightly runs the same script on main and measures it: above 3/4 of the
//! queue job's timeout the night is red and opens its issue. The rules
//! below keep that measurement tied to the queue job, and keep the script
//! running the test programs side by side. A file of its own, so pull
//! requests that add workflow rules to `workflows.rs` do not collide with it.

use std::fs;
use std::path::{Path, PathBuf};

/// The script of the coverage run that the test map is made from.
const COVERAGE: &str = "bash .github/scripts/mutation-coverage.sh";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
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

/// The lines that are not comments.
fn code(text: &str) -> String {
    let mut code = String::new();
    for line in text.lines().filter(|line| !line.trim_start().starts_with('#')) {
        code.push_str(line);
        code.push('\n');
    }
    code
}

/// The timeouts, in minutes, of the jobs that run the coverage script only in
/// the merge group.
fn queue_coverage_timeouts(workflow: &str) -> Vec<(String, u32)> {
    jobs(workflow)
        .into_iter()
        .filter(|(_, job)| {
            let job = code(job);
            job.contains(COVERAGE)
                && job
                    .lines()
                    .find_map(|line| line.strip_prefix("        if: "))
                    .is_some_and(|condition| condition.contains("github.event_name == 'merge_group'"))
        })
        .map(|(key, job)| {
            let minutes = number_after(&job, "timeout-minutes:").unwrap_or_else(|| panic!("job {key} sets no timeout"));
            (key, minutes)
        })
        .collect()
}

/// The nightly measures the coverage run (test-map's output) in a job whose
/// budget is three quarters of the timeout of every queue job that runs the same script,
/// and a red budget job opens the nightly issue like a failed test map.
#[test]
fn the_nightly_fails_before_the_queue_map_times_out() {
    let queue = queue_coverage_timeouts(&read(".github/workflows/ci.yml"));
    assert!(!queue.is_empty(), "no merge queue job runs `{COVERAGE}`");
    let nightly = read(".github/workflows/mutation.yml");
    let all = jobs(&nightly);
    let map = all
        .iter()
        .find(|(_, job)| code(job).contains(COVERAGE))
        .map(|(key, job)| (key.clone(), job.clone()))
        .expect("the nightly runs the coverage script");
    assert!(
        map.1
            .contains("coverage-seconds: ${{ steps.coverage.outputs.seconds }}"),
        "mutation.yml: job {} must give the seconds of its coverage step as output coverage-seconds",
        map.0
    );
    let budget = all
        .iter()
        .find(|(_, job)| job.contains(&format!("needs.{}.outputs.coverage-seconds", map.0)))
        .map(|(key, job)| (key.clone(), job.clone()))
        .expect("a nightly job checks the seconds of the coverage run");
    let seconds = number_after(&budget.1, "BUDGET_SECONDS:").expect("BUDGET_SECONDS");
    for (key, minutes) in &queue {
        assert_eq!(
            seconds * 4,
            minutes * 60 * 3,
            "mutation.yml: BUDGET_SECONDS of job {} must be three quarters of the timeout of ci.yml job {key} ({minutes} minutes)",
            budget.0
        );
    }
    let issue = all
        .iter()
        .find(|(key, _)| key == "failure-issue")
        .map(|(_, job)| job.clone())
        .expect("the nightly's failure-issue job");
    assert!(
        issue.contains(&format!(
            "contains(fromJSON('[\"failure\",\"cancelled\"]'), needs.{}.result)",
            budget.0
        )),
        "mutation.yml: failure-issue must open the issue when {} fails",
        budget.0
    );
}

/// The coverage script starts the test programs side by side, one per core,
/// not one after the other through `cargo test` (the run that outgrew the
/// queue's timeout), and exports their coverage the same way.
#[test]
fn the_coverage_script_runs_the_programs_side_by_side() {
    let script = code(&read(".github/scripts/mutation-coverage.sh"));
    assert!(script.contains("jobs=$(nproc)"), "one program per core");
    assert_eq!(
        script.matches("-P \"$jobs\"").count(),
        2,
        "the tests and the export each run as many at once as there are cores"
    );
    let serial: Vec<&str> = script
        .lines()
        .filter(|line| line.contains("cargo test") && !line.contains("--no-run"))
        .collect();
    assert_eq!(
        serial,
        Vec::<&str>::new(),
        "cargo test runs the programs one after the other"
    );
}

/// Side by side, which program meets the rows a test committed and left in
/// a database copy is chance (#667): the script fails when a copy keeps a
/// row beyond the framework's own tables.
#[test]
fn the_coverage_script_fails_on_rows_left_in_a_test_database() {
    let script = code(&read(".github/scripts/mutation-coverage.sh"));
    for needed in [
        "FROM pg_database WHERE datname ~ '^${name}_(unit_)?[0-9]+$'",
        "table_name NOT IN ('migrations', 'refreshed_database')",
        "leftovers=1",
    ] {
        assert!(script.contains(needed), "mutation-coverage.sh lacks `{needed}`");
    }
    assert!(
        script.trim_end().ends_with("exit \"$leftovers\""),
        "mutation-coverage.sh must end with the result of the check"
    );
}

#[test]
fn helpers_find_queue_jobs_and_numbers() {
    let workflow = "on:\n    merge_group:\njobs:\n    map:\n        if: github.event_name == 'merge_group'\n        timeout-minutes: 20\n        steps:\n            - run: bash .github/scripts/mutation-coverage.sh\n    other:\n        timeout-minutes: 9\n        steps:\n            # bash .github/scripts/mutation-coverage.sh\n            - run: true\n";
    assert_eq!(queue_coverage_timeouts(workflow), vec![("map".to_owned(), 20)]);
    assert_eq!(number_after("BUDGET_SECONDS: 600\n", "BUDGET_SECONDS:"), Some(600));
    assert_eq!(code("# a\nb\n"), "b\n");
}
