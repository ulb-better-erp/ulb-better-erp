//! Nightly jobs that only the owner can make green (2026-12-23 [V]).
//!
//! The job "Renovate runs (Dependency Dashboard)" of `dependencies.yml` is
//! red until the owner installs the Renovate app (#346, `frage-owner`). No
//! thread can repair it, yet a red nightly stops all new work
//! (okf/ops/way-of-working.md), so the queue offered nothing but the focus
//! for days. A nightly run whose only failed jobs are listed here counts as
//! waiting for the owner, not as red, while the issue of each such job is
//! open and labelled `frage-owner`. Any other failed job, or a closed issue,
//! makes it red again.

use super::github::{Rest, last_run};
use super::labels::{self, QUESTION};
use super::model::{Conclusion, Nightly, OwnerWait, Snapshot};
use serde_json::Value;

/// Workflow file, job name, the issue that asks the owner.
pub const OWNER_JOBS: [(&str, &str, u64); 1] = [("dependencies.yml", "Renovate runs (Dependency Dashboard)", 346)];

/// The issues that a failed run waits for: every failed job of the run is an
/// owner job of its workflow (and at least one job failed); else none.
#[must_use]
pub fn issues_of(workflow: &str, jobs: &[Value]) -> Vec<u64> {
    let failed: Vec<&str> = jobs
        .iter()
        .filter(|job| {
            matches!(
                job.get("conclusion").and_then(Value::as_str),
                Some("failure" | "timed_out")
            )
        })
        .map(|job| job.get("name").and_then(Value::as_str).unwrap_or_default())
        .collect();
    let mut issues = Vec::new();
    for name in &failed {
        match OWNER_JOBS
            .iter()
            .find(|(file, job, _)| *file == workflow && job == name)
        {
            Some((_, _, issue)) => issues.push(*issue),
            None => return Vec::new(),
        }
    }
    issues.sort_unstable();
    issues.dedup();
    issues
}

/// The failed nightly runs that wait only for the owner, read from the jobs
/// of the last run of each workflow that has an owner job.
#[must_use]
pub fn read(rest: &dyn Rest, repo: &str) -> Vec<OwnerWait> {
    let mut workflows: Vec<&str> = OWNER_JOBS.iter().map(|(workflow, ..)| *workflow).collect();
    workflows.dedup();
    workflows
        .into_iter()
        .filter_map(|workflow| {
            let run = last_run(rest, repo, workflow)?;
            if !matches!(
                run.get("conclusion").and_then(Value::as_str),
                Some("failure" | "timed_out")
            ) {
                return None;
            }
            let id = run.get("id").and_then(Value::as_u64)?;
            let jobs = rest
                .get(&format!("repos/{repo}/actions/runs/{id}/jobs?per_page=100"))
                .ok()?
                .get("jobs")?
                .as_array()?
                .clone();
            let issues = issues_of(workflow, &jobs);
            (!issues.is_empty()).then(|| OwnerWait {
                workflow: workflow.to_owned(),
                issues,
            })
        })
        .collect()
}

/// Whether a nightly run stops new work: it failed and does not wait only
/// for open `frage-owner` issues.
#[must_use]
pub fn counts_red(night: &Nightly, snapshot: &Snapshot) -> bool {
    night.conclusion == Conclusion::Failure && !waits_for_owner(night, snapshot)
}

fn waits_for_owner(night: &Nightly, snapshot: &Snapshot) -> bool {
    snapshot
        .owner_waits
        .iter()
        .find(|wait| wait.workflow == night.workflow)
        .is_some_and(|wait| {
            !wait.issues.is_empty()
                && wait.issues.iter().all(|number| {
                    snapshot
                        .issues
                        .iter()
                        .any(|issue| issue.number == *number && labels::has(issue, QUESTION))
                })
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::compute::build_queue;
    use crate::queue::model::{Issue, PackageKind};
    use serde_json::json;
    use std::collections::BTreeMap;

    struct Fake(BTreeMap<String, Value>);

    impl Rest for Fake {
        fn get(&self, path: &str) -> Result<Value, String> {
            self.0.get(path).cloned().ok_or_else(|| format!("no answer for {path}"))
        }
    }

    const RENOVATE: &str = "Renovate runs (Dependency Dashboard)";

    fn issue(number: u64, labels: &[&str]) -> Issue {
        Issue {
            number,
            title: format!("Issue {number}"),
            labels: labels.iter().map(|label| (*label).to_owned()).collect(),
            created_at: format!("2026-12-01T00:00:{:02}Z", number % 60),
            geklaert: Some("2026-12-02T00:00:00Z".to_owned()),
            ..Issue::default()
        }
    }

    fn red(workflow: &str) -> Nightly {
        Nightly {
            workflow: workflow.to_owned(),
            conclusion: Conclusion::Failure,
            url: "u".to_owned(),
        }
    }

    /// Open `frage-owner` issue 346, a ready issue 7 and a red dependencies run
    /// whose only failed job is the Renovate job.
    fn waiting() -> Snapshot {
        Snapshot {
            moment: "2026-12-23T10:00:00Z".to_owned(),
            issues: vec![issue(346, &["frage-owner"]), issue(7, &["ready"])],
            nightly: vec![red("dependencies.yml")],
            owner_waits: vec![OwnerWait {
                workflow: "dependencies.yml".to_owned(),
                issues: vec![346],
            }],
            ..Snapshot::default()
        }
    }

    fn keys(snapshot: &Snapshot) -> Vec<String> {
        build_queue(snapshot)
            .packages
            .iter()
            .filter(|package| package.kind == PackageKind::New)
            .map(|package| package.name.clone())
            .collect()
    }

    #[test]
    fn only_owner_jobs_failed_means_waiting_for_their_issues() {
        let jobs = |renovate: &str, advisories: &str| {
            vec![
                json!({"name": "Advisories on main", "conclusion": advisories}),
                json!({"name": RENOVATE, "conclusion": renovate}),
            ]
        };
        assert_eq!(issues_of("dependencies.yml", &jobs("failure", "success")), vec![346]);
        assert_eq!(issues_of("dependencies.yml", &jobs("timed_out", "skipped")), vec![346]);
        // Another failed job is a real repair.
        assert_eq!(
            issues_of("dependencies.yml", &jobs("failure", "failure")),
            Vec::<u64>::new()
        );
        assert_eq!(
            issues_of("dependencies.yml", &jobs("success", "failure")),
            Vec::<u64>::new()
        );
        // Nothing failed: nothing to wait for.
        assert_eq!(
            issues_of("dependencies.yml", &jobs("success", "success")),
            Vec::<u64>::new()
        );
        // The job name counts only in its own workflow.
        assert_eq!(
            issues_of("mutation.yml", &jobs("failure", "success")),
            Vec::<u64>::new()
        );
    }

    #[test]
    fn a_red_run_waiting_for_the_owner_does_not_stop_new_work() {
        let data = waiting();
        assert!(!counts_red(&data.nightly[0], &data));
        assert_eq!(keys(&data), vec!["issue-7"]);
    }

    #[test]
    fn a_closed_or_unlabelled_owner_issue_makes_the_run_red_again() {
        let mut closed = waiting();
        closed.issues.remove(0);
        assert!(counts_red(&closed.nightly[0], &closed));
        assert_eq!(keys(&closed), vec!["nightly-dependencies"]);
        let mut answered = waiting();
        answered.issues[0].labels.clear();
        assert!(counts_red(&answered.nightly[0], &answered));
        let mut empty = waiting();
        empty.owner_waits[0].issues.clear();
        assert!(counts_red(&empty.nightly[0], &empty));
    }

    #[test]
    fn a_wait_of_another_workflow_does_not_excuse_a_red_run() {
        let mut data = waiting();
        data.nightly = vec![red("mutation.yml")];
        assert!(counts_red(&data.nightly[0], &data));
        assert_eq!(keys(&data), vec!["nightly-mutation"]);
        let mut green = waiting();
        green.nightly[0].conclusion = Conclusion::Success;
        assert!(!counts_red(&green.nightly[0], &green));
    }

    #[test]
    fn the_wait_is_read_from_the_jobs_of_the_last_run() {
        let runs = |conclusion: &str| json!({"workflow_runs": [{"id": 9, "conclusion": conclusion, "html_url": "h", "created_at": "2026-12-23T01:00:00Z"}]});
        let fake = |conclusion: &str, jobs: Value| {
            Fake(BTreeMap::from([
                (
                    "repos/o/r/actions/workflows/dependencies.yml/runs?event=schedule&branch=main&status=completed&per_page=1"
                        .to_owned(),
                    runs(conclusion),
                ),
                ("repos/o/r/actions/runs/9/jobs?per_page=100".to_owned(), jobs),
            ]))
        };
        let only_renovate = json!({"jobs": [
            {"name": "Advisories on main", "conclusion": "success"},
            {"name": RENOVATE, "conclusion": "failure"}
        ]});
        assert_eq!(
            read(&fake("failure", only_renovate.clone()), "o/r"),
            vec![OwnerWait {
                workflow: "dependencies.yml".to_owned(),
                issues: vec![346]
            }]
        );
        assert_eq!(read(&fake("success", only_renovate), "o/r"), Vec::new());
        let both = json!({"jobs": [
            {"name": "Advisories on main", "conclusion": "failure"},
            {"name": RENOVATE, "conclusion": "failure"}
        ]});
        assert_eq!(read(&fake("failure", both), "o/r"), Vec::new());
        assert_eq!(read(&Fake(BTreeMap::new()), "o/r"), Vec::new());
    }

    /// Not an owner job but the same kind of wait (2026-12-23 [V]): a focus
    /// issue that is built and only waits for its acceptance held the free
    /// places; `status: abnahme` takes it out of the work like `frage-owner`.
    #[test]
    fn an_issue_waiting_for_acceptance_is_no_work() {
        let mut data = waiting();
        data.issues.push(issue(8, &["prio:hoch", "fokus"]));
        assert_eq!(keys(&data), vec!["issue-8", "issue-7"]);
        data.issues[2].labels.push("status: abnahme".to_owned());
        assert_eq!(keys(&data), vec!["issue-7"]);
        let queue = build_queue(&data);
        let blocked = queue.blocked.iter().find(|item| item.number == 8).unwrap();
        assert_eq!(blocked.reasons, vec!["status: abnahme".to_owned()]);
        // It holds no builder place either.
        assert_eq!(queue.builders.active, 0);
    }

    #[test]
    fn every_owner_job_is_a_job_of_its_nightly_workflow() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
        for (workflow, job, _) in OWNER_JOBS {
            assert!(
                crate::queue::github::NIGHTLY.contains(&workflow),
                "{workflow} is no nightly workflow"
            );
            let text = std::fs::read_to_string(folder.join(workflow)).unwrap();
            assert!(
                text.contains(&format!("name: {job}")),
                "{workflow} has no job named {job:?}"
            );
        }
    }
}
