//! A job cut off by its `timeout-minutes` ends as `cancelled`, not
//! `failure`. The nightly mutation run of 2026-12-18 lost a shard that way,
//! and its issue job, which asked only for `failure`, was skipped: the red
//! night opened no issue (#758, #615). A file of its own, so pull requests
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
