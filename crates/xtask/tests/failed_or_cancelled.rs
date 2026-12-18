//! A job cut off by its `timeout-minutes` ends as `cancelled`, not
//! `failure`. The nightly mutation run of 2026-12-18 lost a shard that way,
//! and its issue job, which asked only for `failure`, was skipped: the red
//! night opened no issue (#758, #615). Also: a step output that hides a
//! failing command. A file of its own, so pull requests
//! that add workflow rules to `workflows.rs` do not collide with it.

use std::fs;
use std::path::Path;

/// The jobs named in `needs.<job>.result == 'failure'` comparisons of the
/// text: each such condition misses the same job ending as cancelled.
fn failure_only(text: &str) -> Vec<String> {
    text.match_indices("needs.")
        .filter_map(|(at, _)| {
            let rest = &text[at + "needs.".len()..];
            let (job, tail) = rest.split_once(".result")?;
            let tail = tail.trim_start();
            let compared = tail.strip_prefix("==")?.trim_start();
            (compared.starts_with("'failure'") && !job.contains([' ', '\n'])).then(|| job.to_owned())
        })
        .collect()
}

/// No workflow tests a needed job's result for `failure` alone: a job that
/// fails must also be noticed when it is cancelled, written as
/// `contains(fromJSON('["failure","cancelled"]'), needs.<job>.result)`.
#[test]
fn no_workflow_takes_a_cancelled_job_for_a_passed_one() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        for job in failure_only(&text) {
            offenders.push(format!(
                "{}: needs.{job}.result == 'failure' misses a cancelled (timed-out) job; \
                 use contains(fromJSON('[\"failure\",\"cancelled\"]'), needs.{job}.result)",
                path.display()
            ));
        }
    }
    assert_eq!(offenders, Vec::<String>::new());
}

#[test]
fn failure_only_finds_the_comparison_and_not_the_contains_form() {
    assert_eq!(
        failure_only("if: needs.map.result == 'failure' || needs.b.result != 'failure'"),
        vec!["map".to_owned()]
    );
    assert_eq!(
        failure_only("if: contains(fromJSON('[\"failure\",\"cancelled\"]'), needs.map.result)"),
        Vec::<String>::new()
    );
}

/// The nightly's issue job asks for every needed job ending as cancelled.
#[test]
fn the_nightly_issue_job_opens_on_a_cancelled_job() {
    let text = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/mutation.yml"))
        .expect("mutation.yml");
    let (_, job) = text.split_once("\n    failure-issue:\n").expect("job failure-issue");
    let (head, _) = job.split_once("steps:").expect("steps");
    for needed in ["test-map", "mutation-shard", "mutation-v3", "mutation", "codeql"] {
        assert!(
            head.contains(&format!(
                "contains(fromJSON('[\"failure\",\"cancelled\"]'), needs.{needed}.result)"
            )),
            "failure-issue does not open on a cancelled {needed}"
        );
    }
}

/// The lines of a workflow or script that append a command's output to
/// `$GITHUB_OUTPUT` or `$GITHUB_ENV` within one `echo` or `printf`: the
/// line's exit status is the echo's, so a failing command writes an empty
/// value and the step passes (found in review of #758).
fn hidden_failures(text: &str) -> Vec<String> {
    text.lines()
        .filter(|line| line.contains(">> \"$GITHUB_OUTPUT\"") || line.contains(">> \"$GITHUB_ENV\""))
        .filter(|line| line.match_indices("$(").any(|(at, _)| !line[at + 2..].starts_with('(')))
        .map(|line| line.trim().to_owned())
        .collect()
}

/// No workflow and no script writes `$(command)` straight into a step
/// output or the environment: assigned to a variable first, the failing
/// command fails the step (`set -e`, the default shell of a run step).
#[test]
fn no_step_output_hides_a_failing_command() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github");
    let mut offenders = Vec::new();
    for folder in ["workflows", "scripts"] {
        for entry in fs::read_dir(root.join(folder)).expect("folder") {
            let path = entry.expect("entry").path();
            let text = fs::read_to_string(&path).expect("file");
            for line in hidden_failures(&text) {
                offenders.push(format!(
                    "{}: `{line}` hides a failing command; assign it first",
                    path.display()
                ));
            }
        }
    }
    assert_eq!(offenders, Vec::<String>::new());
}

#[test]
fn hidden_failures_sees_commands_and_not_arithmetic() {
    let text = "echo \"a=$(make)\" >> \"$GITHUB_OUTPUT\"\necho \"b=$((1 + 2))\" >> \"$GITHUB_OUTPUT\"\necho \"c=$c\" >> \"$GITHUB_ENV\"\nx=$(make)\n";
    assert_eq!(
        hidden_failures(text),
        vec!["echo \"a=$(make)\" >> \"$GITHUB_OUTPUT\"".to_owned()]
    );
}
