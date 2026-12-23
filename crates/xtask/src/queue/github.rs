//! Reads the snapshot from the GitHub REST API (through `gh api`, as in the
//! reference). Only what the queue needs is read: comments, blockers and
//! sub-issues only of candidates and of issues being built.

use super::labels::{self, IN_PROGRESS, IN_REVIEW, QUESTION};
use super::model::{Child, CiGate, Conclusion, Issue, MergeState, Nightly, Pull};
use serde_json::Value;

/// A GET of the REST API: the path below `https://api.github.com/`.
pub trait Rest {
    /// # Errors
    ///
    /// The request failed or did not return JSON.
    fn get(&self, path: &str) -> Result<Value, String>;
}

/// The nightly workflows whose last run on `main` is read.
pub const NIGHTLY: [&str; 2] = ["mutation.yml", "dependencies.yml"];

const DECISION_STARTS: [&str; 3] = ["geklärt", "clarified", "owner decision"];
const PAGE_SIZE: usize = 100;

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or_default()
}

/// All items of a list endpoint, page by page (`--paginate` can stop after the first page).
///
/// # Errors
///
/// A failed request, or a page that is no array.
pub fn pages(rest: &dyn Rest, path: &str) -> Result<Vec<Value>, String> {
    let separator = if path.contains('?') { '&' } else { '?' };
    let mut items = Vec::new();
    for page in 1.. {
        let found = rest.get(&format!("{path}{separator}per_page={PAGE_SIZE}&page={page}"))?;
        let list = found.as_array().ok_or_else(|| format!("{path}: no list"))?;
        items.extend(list.iter().cloned());
        if list.len() < PAGE_SIZE {
            break;
        }
    }
    Ok(items)
}

/// Whether a comment starts with a decision word.
#[must_use]
pub fn is_decision(body: &str) -> bool {
    let start = body.trim_start().to_lowercase();
    DECISION_STARTS.iter().any(|word| start.starts_with(word))
}

/// Whether the owner wrote it: the owner's login, or OWNER or MEMBER (in an
/// organization GitHub reports owners as MEMBER, reference #764). The owner
/// delegated decisions to Claude on 2026-12-08; Claude posts with the owner's
/// account, so its decision comments count too.
#[must_use]
pub fn by_owner(item: &Value, owner: &str) -> bool {
    let association = text(item, "author_association");
    let login = item.pointer("/user/login").and_then(Value::as_str).unwrap_or_default();
    association == "OWNER" || association == "MEMBER" || login.eq_ignore_ascii_case(owner)
}

/// The issue numbers a description works on: "Part of #n" (the way of
/// working, okf/ops/way-of-working.md), and the older "Closes", "Fixes" or
/// "Resolves" followed by `#n`.
#[must_use]
pub fn closes_of(body: &str) -> Vec<u64> {
    let lower = body.to_lowercase();
    let mut found = Vec::new();
    for word in ["part of", "closes", "fixes", "resolves"] {
        for (at, _) in lower.match_indices(word) {
            // A whole word only: "discloses #4" names no issue (#612).
            if lower[..at].chars().next_back().is_some_and(char::is_alphanumeric) {
                continue;
            }
            let rest = lower[at + word.len()..].trim_start_matches([':', ' ']);
            let digits: String = rest
                .strip_prefix('#')
                .unwrap_or("")
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            found.extend(digits.parse::<u64>().ok());
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

/// The number at the end of an API address such as `…/issues/12`.
#[must_use]
pub fn tail_number(address: &str) -> Option<u64> {
    address.rsplit('/').next()?.parse().ok().filter(|number| *number > 0)
}

/// What an issue needs read beyond its record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reads {
    pub comments: bool,
    pub blockers: bool,
    pub children: bool,
}

#[must_use]
pub fn reads_of(record: &Value, issue: &Issue) -> Reads {
    let candidate = labels::stage(issue).is_some();
    let taken = [QUESTION, IN_PROGRESS, IN_REVIEW]
        .iter()
        .any(|label| labels::has(issue, label));
    let sub_issues = record
        .pointer("/sub_issues_summary/total")
        .and_then(Value::as_u64)
        .unwrap_or(1);
    Reads {
        comments: (candidate || taken) && number(record, "comments") > 0,
        blockers: candidate && !taken,
        children: (candidate || taken) && sub_issues > 0,
    }
}

/// The record of the list endpoint as an issue, without the extra reads.
#[must_use]
pub fn issue_of(record: &Value) -> Issue {
    let labels = record
        .get("labels")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |list| list.iter().map(|label| text(label, "name")).collect());
    Issue {
        number: number(record, "number"),
        title: text(record, "title"),
        labels,
        created_at: text(record, "created_at"),
        parent: record
            .get("parent_issue_url")
            .and_then(Value::as_str)
            .and_then(tail_number),
        body: text(record, "body"),
        ..Issue::default()
    }
}

fn read_decisions(rest: &dyn Rest, base: &str, owner: &str, issue: &mut Issue) -> Result<(), String> {
    let comments = pages(rest, &format!("{base}/issues/{}/comments", issue.number))?;
    let found: Vec<&Value> = comments
        .iter()
        .filter(|item| by_owner(item, owner) && is_decision(&text(item, "body")))
        .collect();
    issue.geklaert = found.first().map(|item| text(item, "created_at"));
    issue.decisions = found.iter().map(|item| text(item, "body")).collect();
    Ok(())
}

fn read_relations(rest: &dyn Rest, base: &str, reads: Reads, issue: &mut Issue) -> Result<(), String> {
    let path = |what: &str| format!("{base}/issues/{}/{what}", issue.number);
    if reads.blockers {
        let blockers = pages(rest, &path("dependencies/blocked_by"))?;
        issue.blocked_by = blockers
            .iter()
            .filter(|item| text(item, "state") == "open")
            .map(|item| number(item, "number"))
            .collect();
    }
    if reads.children {
        let children = pages(rest, &path("sub_issues"))?;
        issue.children = children
            .iter()
            .map(|item| Child {
                number: number(item, "number"),
                closed: text(item, "state") == "closed",
            })
            .collect();
    }
    if labels::has(issue, IN_PROGRESS) {
        let events = pages(rest, &path("events"))?;
        issue.progress_since = events
            .iter()
            .filter(|item| {
                text(item, "event") == "labeled"
                    && item.pointer("/label/name").and_then(Value::as_str) == Some(IN_PROGRESS)
            })
            .map(|item| text(item, "created_at"))
            .next_back();
    }
    Ok(())
}

/// The open issues (pull requests left out) with what the queue needs of them.
///
/// # Errors
///
/// A failed request.
pub fn read_issues(rest: &dyn Rest, repo: &str, owner: &str) -> Result<Vec<Issue>, String> {
    let base = format!("repos/{repo}");
    let records = pages(rest, &format!("{base}/issues?state=open"))?;
    let mut issues = Vec::new();
    for record in records.iter().filter(|record| record.get("pull_request").is_none()) {
        let mut issue = issue_of(record);
        let reads = reads_of(record, &issue);
        if reads.comments {
            read_decisions(rest, &base, owner, &mut issue)?;
        }
        read_relations(rest, &base, reads, &mut issue)?;
        issues.push(issue);
    }
    issues.sort_by_key(|issue| issue.number);
    Ok(issues)
}

/// The result of the check run "CI Gate": one not finished makes it pending,
/// else the newest one with a result counts; skipped or cancelled only is pending.
#[must_use]
pub fn ci_gate_of(runs: &[Value]) -> CiGate {
    let gates: Vec<&Value> = runs.iter().filter(|run| text(run, "name") == "CI Gate").collect();
    if gates.is_empty() {
        // The gate job is created only once the jobs it needs have run; any
        // other run still going means the CI is running, not missing.
        return if runs.iter().any(|run| text(run, "status") != "completed") {
            CiGate::Pending
        } else {
            CiGate::None
        };
    }
    if gates.iter().any(|run| text(run, "status") != "completed") {
        return CiGate::Pending;
    }
    let mut decided: Vec<(u64, CiGate)> = gates
        .iter()
        .filter_map(|run| match text(run, "conclusion").as_str() {
            "success" => Some((number(run, "id"), CiGate::Success)),
            "failure" | "timed_out" => Some((number(run, "id"), CiGate::Failure)),
            _ => None,
        })
        .collect();
    decided.sort_by_key(|(id, _)| *id);
    decided.last().map_or(CiGate::Pending, |(_, gate)| *gate)
}

#[must_use]
pub fn merge_state_of(text: &str) -> MergeState {
    match text {
        "clean" | "unstable" | "has_hooks" => MergeState::Clean,
        "behind" => MergeState::Behind,
        "dirty" => MergeState::Dirty,
        "blocked" => MergeState::Blocked,
        _ => MergeState::Unknown,
    }
}

fn read_pull(rest: &dyn Rest, base: &str, number: u64) -> Result<Pull, String> {
    let detail = rest.get(&format!("{base}/pulls/{number}"))?;
    let sha = detail.pointer("/head/sha").and_then(Value::as_str).unwrap_or_default();
    let branch = detail
        .pointer("/head/ref")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let runs = rest.get(&format!("{base}/commits/{sha}/check-runs?per_page=100"))?;
    let runs = runs
        .get("check_runs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let files = if branch.starts_with("claude/") {
        pages(rest, &format!("{base}/pulls/{number}/files"))?
            .iter()
            .map(|file| text(file, "filename"))
            .collect()
    } else {
        Vec::new()
    };
    Ok(Pull {
        number,
        title: text(&detail, "title"),
        author: detail
            .pointer("/user/login")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        draft: detail.get("draft").and_then(Value::as_bool).unwrap_or(false),
        created_at: text(&detail, "created_at"),
        ci_gate: ci_gate_of(&runs),
        state: merge_state_of(&text(&detail, "mergeable_state")),
        closes: closes_of(&text(&detail, "body")),
        labels: detail
            .get("labels")
            .and_then(Value::as_array)
            .map(|labels| labels.iter().map(|label| text(label, "name")).collect())
            .unwrap_or_default(),
        branch,
        files,
    })
}

/// The open pull requests with CI result, merge state and, for own ones, their files.
///
/// # Errors
///
/// A failed request.
pub fn read_pulls(rest: &dyn Rest, repo: &str) -> Result<Vec<Pull>, String> {
    let base = format!("repos/{repo}");
    let list = pages(rest, &format!("{base}/pulls?state=open"))?;
    let mut numbers: Vec<u64> = list.iter().map(|item| number(item, "number")).collect();
    numbers.sort_unstable();
    numbers
        .into_iter()
        .map(|number| read_pull(rest, &base, number))
        .collect()
}

/// Events whose runs on `main` count as a night: the schedule, and a run
/// started by hand to check a fix. A run by hand after the last scheduled
/// night is the newer word on `main` (2026-12-11: a fixed night kept the
/// queue pointing at the red scheduled run of the day before).
pub const NIGHT_EVENTS: [&str; 2] = ["schedule", "workflow_dispatch"];

/// The last completed run of `workflow` on `main`, scheduled or started by
/// hand, whichever is newer.
#[must_use]
pub fn last_run(rest: &dyn Rest, repo: &str, workflow: &str) -> Option<Value> {
    NIGHT_EVENTS
        .iter()
        .filter_map(|event| {
            let path = format!(
                "repos/{repo}/actions/workflows/{workflow}/runs?event={event}&branch=main&status=completed&per_page=1"
            );
            rest.get(&path).ok()?.pointer("/workflow_runs/0").cloned()
        })
        .max_by(|a, b| text(a, "created_at").cmp(&text(b, "created_at")))
}

/// The last completed run of each nightly workflow on `main`, scheduled or
/// started by hand, whichever is newer; a workflow that is not on `main`
/// yet has no run and is left out.
#[must_use]
pub fn read_nightly(rest: &dyn Rest, repo: &str) -> Vec<Nightly> {
    NIGHTLY
        .iter()
        .filter_map(|workflow| {
            let run = last_run(rest, repo, workflow)?;
            let run = &run;
            let conclusion = match text(run, "conclusion").as_str() {
                "success" => Conclusion::Success,
                "failure" | "timed_out" => Conclusion::Failure,
                _ => Conclusion::None,
            };
            Some(Nightly {
                workflow: (*workflow).to_owned(),
                conclusion,
                url: text(run, "html_url"),
            })
        })
        .collect()
}

/// The names of the remote branches `claude/…`, sorted.
///
/// # Errors
///
/// A failed request.
pub fn read_branches(rest: &dyn Rest, repo: &str) -> Result<Vec<String>, String> {
    let list = pages(rest, &format!("repos/{repo}/branches"))?;
    let mut names: Vec<String> = list
        .iter()
        .map(|item| text(item, "name"))
        .filter(|name| name.starts_with("claude/"))
        .collect();
    names.sort();
    Ok(names)
}

/// `owner/name` of a remote address (`https://…/owner/name(.git)`, `git@host:owner/name.git`).
#[must_use]
pub fn repo_of(remote: &str) -> Option<String> {
    let trimmed = remote.trim().trim_end_matches('/').trim_end_matches(".git");
    let mut parts = trimmed.rsplit(['/', ':']);
    let name = parts.next().filter(|part| !part.is_empty())?;
    let owner = parts.next().filter(|part| !part.is_empty())?;
    Some(format!("{owner}/{name}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    /// Answers from a map; an unknown path fails.
    struct Fake(BTreeMap<String, Value>);

    impl Rest for Fake {
        fn get(&self, path: &str) -> Result<Value, String> {
            self.0.get(path).cloned().ok_or_else(|| format!("unexpected {path}"))
        }
    }

    fn fake(pairs: Vec<(&str, Value)>) -> Fake {
        Fake(
            pairs
                .into_iter()
                .map(|(path, value)| (path.to_owned(), value))
                .collect(),
        )
    }

    const R: &str = "repos/o/r";

    #[test]
    fn pages_until_a_short_page() {
        let full: Vec<Value> = (0..100).map(|number| json!(number)).collect();
        let rest = fake(vec![
            ("x?a=1&per_page=100&page=1", Value::Array(full)),
            ("x?a=1&per_page=100&page=2", json!([100])),
            ("y?per_page=100&page=1", json!({})),
        ]);
        assert_eq!(pages(&rest, "x?a=1").unwrap().len(), 101);
        assert_eq!(pages(&rest, "y"), Err("y: no list".to_owned()));
        assert_eq!(pages(&rest, "z"), Err("unexpected z?per_page=100&page=1".to_owned()));
    }

    #[test]
    fn decisions_and_owners() {
        assert!(is_decision("  Geklärt: yes"));
        assert!(is_decision("CLARIFIED"));
        assert!(is_decision("Owner decision: x"));
        assert!(!is_decision("Not geklärt"));
        assert!(by_owner(&json!({"author_association": "OWNER"}), "o"));
        assert!(by_owner(&json!({"author_association": "MEMBER"}), "o"));
        assert!(by_owner(
            &json!({"author_association": "NONE", "user": {"login": "Heiss"}}),
            "heiss"
        ));
        assert!(!by_owner(
            &json!({"author_association": "CONTRIBUTOR", "user": {"login": "x"}}),
            "heiss"
        ));
    }

    #[test]
    fn closes_and_addresses() {
        assert_eq!(
            closes_of("Closes #3, fixes: #1 and Resolves #2; closes 4; closes #3"),
            vec![1, 2, 3]
        );
        assert_eq!(closes_of("nothing"), Vec::<u64>::new());
        assert_eq!(closes_of("Part of #7, part of: #5"), vec![5, 7]);
        assert_eq!(
            closes_of("discloses #4, counterpart of #6, prefixes #8"),
            Vec::<u64>::new()
        );
        assert_eq!(tail_number("https://api.github.com/repos/o/r/issues/12"), Some(12));
        assert_eq!(tail_number("x/0"), None);
        assert_eq!(tail_number("x/y"), None);
    }

    #[test]
    fn remotes() {
        assert_eq!(
            repo_of("https://github.com/ulb-better-erp/ulb-better-erp.git\n"),
            Some("ulb-better-erp/ulb-better-erp".to_owned())
        );
        assert_eq!(repo_of("git@github.com:o/r.git"), Some("o/r".to_owned()));
        assert_eq!(repo_of("http://proxy@127.0.0.1:1/git/o/r/"), Some("o/r".to_owned()));
        assert_eq!(repo_of("r"), None);
        assert_eq!(repo_of(""), None);
        assert_eq!(repo_of("/r"), None);
    }

    #[test]
    fn what_an_issue_needs_read() {
        let record = |comments: u64, total: Option<u64>| match total {
            Some(total) => json!({"comments": comments, "sub_issues_summary": {"total": total}}),
            None => json!({"comments": comments}),
        };
        let with = |labels: &[&str]| Issue {
            labels: labels.iter().map(|label| (*label).to_owned()).collect(),
            ..Issue::default()
        };
        let all = Reads {
            comments: true,
            blockers: true,
            children: true,
        };
        assert_eq!(reads_of(&record(1, None), &with(&["ready"])), all);
        assert_eq!(
            reads_of(&record(0, Some(0)), &with(&["ready"])),
            Reads {
                comments: false,
                blockers: true,
                children: false
            }
        );
        assert_eq!(
            reads_of(&record(2, Some(1)), &with(&["in review"])),
            Reads {
                comments: true,
                blockers: false,
                children: true
            }
        );
        assert_eq!(
            reads_of(&record(2, Some(1)), &with(&["ready", "frage-owner"])),
            Reads {
                comments: true,
                blockers: false,
                children: true
            }
        );
        assert_eq!(
            reads_of(&record(2, Some(1)), &with(&["feature"])),
            Reads {
                comments: false,
                blockers: false,
                children: false
            }
        );
        assert!(reads_of(&record(2, Some(1)), &with(&["in progress"])).comments);
    }

    #[test]
    #[expect(clippy::too_many_lines, reason = "one fake GitHub with its answers")]
    fn reads_issues_with_decisions_blockers_children_and_progress() {
        let rest = fake(vec![
            (
                "repos/o/r/issues?state=open&per_page=100&page=1",
                json!([
                    {"number": 2, "title": "B", "labels": [{"name": "in progress"}], "created_at": "c2", "comments": 0, "body": "b",
                     "parent_issue_url": "https://api.github.com/repos/o/r/issues/1", "sub_issues_summary": {"total": 0}},
                    {"number": 1, "title": "A", "labels": [{"name": "ready"}], "created_at": "c1", "comments": 2, "body": null},
                    {"number": 3, "title": "PR", "labels": [], "pull_request": {}},
                ]),
            ),
            (
                "repos/o/r/issues/1/comments?per_page=100&page=1",
                json!([
                    {"body": "Geklärt by a stranger", "created_at": "t0", "author_association": "NONE", "user": {"login": "x"}},
                    {"body": "a question", "created_at": "t1", "author_association": "OWNER"},
                    {"body": "Geklärt: one", "created_at": "t2", "author_association": "OWNER"},
                    {"body": "Clarified: two", "created_at": "t3", "user": {"login": "o"}},
                ]),
            ),
            (
                "repos/o/r/issues/1/dependencies/blocked_by?per_page=100&page=1",
                json!([{"number": 9, "state": "open"}, {"number": 8, "state": "closed"}]),
            ),
            (
                "repos/o/r/issues/1/sub_issues?per_page=100&page=1",
                json!([{"number": 2, "state": "open"}, {"number": 4, "state": "closed"}]),
            ),
            (
                "repos/o/r/issues/2/events?per_page=100&page=1",
                json!([
                    {"event": "labeled", "label": {"name": "in progress"}, "created_at": "e1"},
                    {"event": "labeled", "label": {"name": "ready"}, "created_at": "e2"},
                    {"event": "labeled", "label": {"name": "in progress"}, "created_at": "e3"},
                    {"event": "unlabeled", "label": {"name": "in progress"}, "created_at": "e4"},
                ]),
            ),
        ]);
        let issues = read_issues(&rest, "o/r", "o").unwrap();
        assert_eq!(issues.len(), 2);
        let (first, second) = (&issues[0], &issues[1]);
        assert_eq!(
            (
                first.number,
                first.title.as_str(),
                first.body.as_str(),
                first.created_at.as_str()
            ),
            (1, "A", "", "c1")
        );
        assert_eq!(first.geklaert.as_deref(), Some("t2"));
        assert_eq!(first.decisions, vec!["Geklärt: one", "Clarified: two"]);
        assert_eq!(first.blocked_by, vec![9]);
        assert_eq!(
            first.children,
            vec![
                Child {
                    number: 2,
                    closed: false
                },
                Child {
                    number: 4,
                    closed: true
                }
            ]
        );
        assert_eq!(first.progress_since, None);
        assert_eq!(
            (second.parent, second.labels.clone(), second.progress_since.as_deref()),
            (Some(1), vec!["in progress".to_owned()], Some("e3"))
        );
        assert_eq!((second.children.clone(), second.body.as_str()), (Vec::new(), "b"));
    }

    #[test]
    fn the_ci_gate_of_check_runs() {
        let run = |id: u64, name: &str, status: &str, conclusion: &str| json!({"id": id, "name": name, "status": status, "conclusion": conclusion});
        assert_eq!(ci_gate_of(&[run(1, "Other", "completed", "failure")]), CiGate::None);
        assert_eq!(ci_gate_of(&[]), CiGate::None);
        assert_eq!(
            ci_gate_of(&[run(1, "Other", "completed", "success"), run(2, "Rust", "queued", "")]),
            CiGate::Pending
        );
        assert_eq!(
            ci_gate_of(&[
                run(1, "CI Gate", "in_progress", ""),
                run(2, "CI Gate", "completed", "success")
            ]),
            CiGate::Pending
        );
        assert_eq!(
            ci_gate_of(&[
                run(1, "CI Gate", "completed", "success"),
                run(2, "CI Gate", "completed", "failure")
            ]),
            CiGate::Failure
        );
        assert_eq!(
            ci_gate_of(&[
                run(3, "CI Gate", "completed", "success"),
                run(2, "CI Gate", "completed", "timed_out")
            ]),
            CiGate::Success
        );
        assert_eq!(
            ci_gate_of(&[run(1, "CI Gate", "completed", "skipped")]),
            CiGate::Pending
        );
        for (text, state) in [
            ("clean", MergeState::Clean),
            ("unstable", MergeState::Clean),
            ("has_hooks", MergeState::Clean),
            ("behind", MergeState::Behind),
            ("dirty", MergeState::Dirty),
            ("blocked", MergeState::Blocked),
            ("unknown", MergeState::Unknown),
        ] {
            assert_eq!(merge_state_of(text), state);
        }
    }

    #[test]
    #[expect(clippy::too_many_lines, reason = "one fake GitHub with its answers")]
    fn reads_pulls_nightly_and_branches() {
        let detail = |number: u64, branch: &str| {
            json!({"number": number, "title": format!("T{number}"), "draft": number == 5, "created_at": "c", "user": {"login": "u"},
                   "head": {"ref": branch, "sha": format!("s{number}")}, "mergeable_state": "behind", "body": "Closes #7",
                   "labels": [{"name": "infrastructure"}]})
        };
        let rest = fake(vec![
            (
                &format!("{R}/pulls?state=open&per_page=100&page=1"),
                json!([{"number": 6}, {"number": 5}]),
            ),
            (&format!("{R}/pulls/5"), detail(5, "claude/x-7")),
            (&format!("{R}/pulls/6"), detail(6, "renovate/y")),
            (
                &format!("{R}/commits/s5/check-runs?per_page=100"),
                json!({"check_runs": [{"id": 1, "name": "CI Gate", "status": "completed", "conclusion": "failure"}]}),
            ),
            (&format!("{R}/commits/s6/check-runs?per_page=100"), json!({})),
            (
                &format!("{R}/pulls/5/files?per_page=100&page=1"),
                json!([{"filename": "src/a.rs"}]),
            ),
            (
                &format!(
                    "{R}/actions/workflows/mutation.yml/runs?event=schedule&branch=main&status=completed&per_page=1"
                ),
                json!({"workflow_runs": [{"conclusion": "timed_out", "html_url": "h"}]}),
            ),
            (
                &format!("{R}/branches?per_page=100&page=1"),
                json!([{"name": "main"}, {"name": "claude/b"}, {"name": "claude/a"}]),
            ),
        ]);
        let pulls = read_pulls(&rest, "o/r").unwrap();
        assert_eq!(pulls.len(), 2);
        let own = &pulls[0];
        assert_eq!(
            (
                own.number,
                own.title.as_str(),
                own.branch.as_str(),
                own.author.as_str(),
                own.draft
            ),
            (5, "T5", "claude/x-7", "u", true)
        );
        assert_eq!(
            (own.ci_gate, own.state, own.closes.clone(), own.files.clone()),
            (
                CiGate::Failure,
                MergeState::Behind,
                vec![7],
                vec!["src/a.rs".to_owned()]
            )
        );
        assert_eq!(own.labels, vec!["infrastructure".to_owned()]);
        assert_eq!(
            (pulls[1].ci_gate, pulls[1].draft, pulls[1].files.len()),
            (CiGate::None, false, 0)
        );
        let nightly = read_nightly(&rest, "o/r");
        assert_eq!(
            nightly,
            vec![Nightly {
                workflow: "mutation.yml".to_owned(),
                conclusion: Conclusion::Failure,
                url: "h".to_owned()
            }]
        );
        assert_eq!(read_nightly(&rest, "o/none"), Vec::new());
        assert_eq!(read_branches(&rest, "o/r").unwrap(), vec!["claude/a", "claude/b"]);
    }

    #[test]
    fn nightly_conclusions() {
        let answer = |conclusion: &str| {
            fake(vec![(
                "repos/o/r/actions/workflows/mutation.yml/runs?event=schedule&branch=main&status=completed&per_page=1",
                json!({"workflow_runs": [{"conclusion": conclusion, "html_url": "h"}]}),
            )])
        };
        assert_eq!(
            read_nightly(&answer("success"), "o/r")[0].conclusion,
            Conclusion::Success
        );
        assert_eq!(
            read_nightly(&answer("failure"), "o/r")[0].conclusion,
            Conclusion::Failure
        );
        assert_eq!(
            read_nightly(&answer("cancelled"), "o/r")[0].conclusion,
            Conclusion::None
        );
        let empty = fake(vec![(
            "repos/o/r/actions/workflows/mutation.yml/runs?event=schedule&branch=main&status=completed&per_page=1",
            json!({"workflow_runs": []}),
        )]);
        assert_eq!(read_nightly(&empty, "o/r"), Vec::new());
    }

    #[test]
    fn a_run_by_hand_after_the_scheduled_night_is_the_newer_word() {
        let path = |event: &str| {
            format!(
                "repos/o/r/actions/workflows/mutation.yml/runs?event={event}&branch=main&status=completed&per_page=1"
            )
        };
        let night = |scheduled: &str, by_hand: &str| {
            fake(vec![
                (
                    &path("schedule"),
                    json!({"workflow_runs": [{"conclusion": "failure", "html_url": "s", "created_at": scheduled}]}),
                ),
                (
                    &path("workflow_dispatch"),
                    json!({"workflow_runs": [{"conclusion": "success", "html_url": "d", "created_at": by_hand}]}),
                ),
            ])
        };
        let newer = read_nightly(&night("2026-12-10T17:00:41Z", "2026-12-11T09:40:00Z"), "o/r");
        assert_eq!((newer[0].conclusion, newer[0].url.as_str()), (Conclusion::Success, "d"));
        let older = read_nightly(&night("2026-12-12T02:23:00Z", "2026-12-11T09:40:00Z"), "o/r");
        assert_eq!((older[0].conclusion, older[0].url.as_str()), (Conclusion::Failure, "s"));
    }

    #[test]
    fn every_nightly_workflow_exists_and_runs_on_a_schedule() {
        // The nightly workflow was renamed once and the queue silently read
        // nothing (2026-12-08); this keeps the list and the files together.
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
        for workflow in NIGHTLY {
            let text = std::fs::read_to_string(folder.join(workflow)).unwrap();
            assert!(text.contains("schedule:"), "{workflow} has no schedule");
            // A fix is checked by a run by hand, which the queue reads too (NIGHT_EVENTS).
            assert!(
                text.contains("workflow_dispatch:"),
                "{workflow} cannot be started by hand"
            );
        }
    }
}
