//! `cargo xtask night-culprit`: the search for the pull request that broke
//! the nightly complete mutation run (port of the reference's
//! `scripts/night-culprit.ts`, #655 there; okf/ops/ci.md).
//!
//! When the nightly run of `mutation.yml` on `main` is red, the merges since
//! the last green nightly run are halved until the first commit at which the
//! files that missed their floor miss it again; one issue names the pull
//! request. It only reads and reports: it opens or updates one issue and
//! never pushes, reverts or re-runs anything.
//!
//! ```text
//! cargo xtask night-culprit plan <run-id>        > plan.json
//! cargo xtask night-culprit bisect <plan.json>   > result.json
//! cargo xtask night-culprit issue <result.json>
//! ```
//!
//! The reference re-runs the failed unit and E2E tests at each step; here
//! the night runs mutation tests, so each step mutates only the files the
//! gate named and checks them against their floors.

mod shell;
mod steps;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The marker of the issue, so a search updates its issue instead of opening another.
pub const MARKER: &str = "<!-- night-culprit -->";

/// The workflow whose scheduled runs are searched.
pub const WORKFLOW: &str = "mutation.yml";

/// Read access to the GitHub REST API.
pub trait Rest {
    /// A JSON answer.
    ///
    /// # Errors
    ///
    /// Fails when the call or the JSON fails.
    fn get(&self, path: &str) -> Result<Value, String>;
    /// A text answer (job logs).
    ///
    /// # Errors
    ///
    /// Fails when the call fails.
    fn text(&self, path: &str) -> Result<String, String>;
}

/// The files the mutation gate named in a log: lines `<file>: <n> % (...) is
/// below the floor ...`, with or without the runner's time stamp in front.
#[must_use]
pub fn failed_files(log: &str) -> Vec<String> {
    let mut files: Vec<String> = log
        .lines()
        .filter(|line| line.contains(" is below the floor "))
        .filter_map(|line| {
            let head = line.split(": ").next()?;
            let file = head.rsplit(' ').next()?.trim_start_matches("::error::");
            std::path::Path::new(file)
                .extension()
                .is_some_and(|extension| extension == "rs")
                .then(|| file.to_owned())
        })
        .collect();
    files.sort();
    files.dedup();
    files
}

/// One tested commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    /// The commit.
    pub commit: String,
    /// Whether the named files missed their floor there.
    pub failing: bool,
}

/// The first bad commit of `commits` (oldest first) when the commit before
/// the first is good: halves the range and tests a commit once. `None` when
/// the last commit tests good (a night-only cause) or there is none.
pub fn bisect(commits: &[String], mut is_bad: impl FnMut(&str) -> bool) -> (Option<String>, Vec<Step>) {
    let mut steps = Vec::new();
    let mut test = |commit: &str| {
        let failing = is_bad(commit);
        steps.push(Step {
            commit: commit.to_owned(),
            failing,
        });
        failing
    };
    let Some(last) = commits.last() else {
        return (None, steps);
    };
    if !test(last) {
        return (None, steps);
    }
    let (mut low, mut high) = (0, commits.len() - 1);
    // Invariant: commits[high] is bad, everything before commits[low] is good.
    // Halving needs fewer rounds than there are commits; the bound keeps a
    // wrong midpoint from looping for ever.
    for _ in 0..commits.len() {
        if low >= high {
            break;
        }
        let middle = low + (high - low) / 2;
        if test(&commits[middle]) {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    (Some(commits[high].clone()), steps)
}

/// What the red night needs searched.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// Head of the last green nightly run.
    pub good: String,
    /// Head of the red run.
    pub failing: String,
    /// The commits after `good` up to `failing`, oldest first.
    pub commits: Vec<String>,
    /// The files below their floor.
    pub files: Vec<String>,
    /// Address of the red run.
    pub run: String,
}

/// The pull request of a commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PullRef {
    /// Its number.
    pub number: u64,
    /// Its title.
    pub title: String,
    /// Its address.
    pub address: String,
}

/// What the search found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// The plan searched.
    pub plan: Plan,
    /// The first failing commit.
    pub culprit: Option<String>,
    /// The tested commits.
    pub steps: Vec<Step>,
    /// The pull request of the culprit.
    pub pull: Option<PullRef>,
}

fn field<'a>(value: &'a Value, key: &str, path: &str) -> Result<&'a str, String> {
    value[key].as_str().ok_or_else(|| format!("{path}: no `{key}`"))
}

/// Reads the red run: the commits since the last green scheduled run and the
/// files its gate named.
///
/// # Errors
///
/// Fails when a call fails or there is no green scheduled run before it.
pub fn plan(rest: &dyn Rest, repo: &str, run_id: &str) -> Result<Plan, String> {
    let path = format!("repos/{repo}/actions/runs/{run_id}");
    let run = rest.get(&path)?;
    let head = field(&run, "head_sha", &path)?.to_owned();
    let created = field(&run, "created_at", &path)?.to_owned();
    let runs_path =
        format!("repos/{repo}/actions/workflows/{WORKFLOW}/runs?event=schedule&branch=main&status=success&per_page=30");
    let green = rest.get(&runs_path)?["workflow_runs"]
        .as_array()
        .and_then(|runs| {
            runs.iter()
                .find(|entry| entry["created_at"].as_str().is_some_and(|at| at < created.as_str()))
                .and_then(|entry| entry["head_sha"].as_str().map(str::to_owned))
        })
        .ok_or("no green nightly run before the red one")?;
    let compare = rest.get(&format!("repos/{repo}/compare/{green}...{head}"))?;
    let commits = compare["commits"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|entry| entry["sha"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let jobs = rest.get(&format!("repos/{repo}/actions/runs/{run_id}/jobs?per_page=100"))?;
    let mut files = Vec::new();
    for job in jobs["jobs"].as_array().into_iter().flatten() {
        if job["conclusion"].as_str() != Some("failure") {
            continue;
        }
        if let Some(id) = job["id"].as_u64() {
            files.extend(failed_files(
                &rest.text(&format!("repos/{repo}/actions/jobs/{id}/logs"))?,
            ));
        }
    }
    files.sort();
    files.dedup();
    Ok(Plan {
        good: green,
        failing: head,
        commits,
        files,
        run: run["html_url"].as_str().unwrap_or_default().to_owned(),
    })
}

/// The pull request GitHub names for a commit.
#[must_use]
pub fn pull_of(rest: &dyn Rest, repo: &str, commit: &str) -> Option<PullRef> {
    let pulls = rest.get(&format!("repos/{repo}/commits/{commit}/pulls")).ok()?;
    let first = pulls.as_array()?.first()?;
    Some(PullRef {
        number: first["number"].as_u64()?,
        title: first["title"].as_str()?.to_owned(),
        address: first["html_url"].as_str()?.to_owned(),
    })
}

fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}

/// The lines that say what the search found.
fn verdict(outcome: &Outcome) -> Vec<String> {
    let plan = &outcome.plan;
    let mut lines = Vec::new();
    match &outcome.culprit {
        None if outcome.steps.is_empty() => lines.push("No culprit found.".to_owned()),
        None => lines.push(format!(
            "The last commit {} met the floors when run again: a night-only cause. No culprit.",
            short(&plan.failing)
        )),
        Some(culprit) => {
            lines.push(match &outcome.pull {
                Some(pull) => format!(
                    "First failing commit: {}, pull request #{} \u{201e}{}\u{201c} ({}).",
                    short(culprit),
                    pull.number,
                    pull.title,
                    pull.address
                ),
                None => format!(
                    "First failing commit: {} (no pull request found for it).",
                    short(culprit)
                ),
            });
            lines.push(String::new());
            lines.push("Steps (oldest side good):".to_owned());
            lines.extend(outcome.steps.iter().map(|step| {
                format!(
                    "* {}: {}",
                    short(&step.commit),
                    if step.failing { "fails" } else { "passes" }
                )
            }));
        }
    }
    lines
}

/// Title and body of the issue.
#[must_use]
pub fn issue_text(outcome: &Outcome) -> (String, String) {
    let plan = &outcome.plan;
    let mut lines = vec![
        MARKER.to_owned(),
        format!(
            "The nightly mutation run {} on main is red. Last green nightly run: {}; red: {}; {} commit(s) in between.",
            plan.run,
            short(&plan.good),
            short(&plan.failing),
            plan.commits.len()
        ),
        String::new(),
    ];
    if plan.files.is_empty() {
        lines.push("No file below its floor could be read from the log; the search did not run.".to_owned());
    } else {
        lines.push("Files below their floor, mutated at each step:".to_owned());
        lines.extend(plan.files.iter().map(|file| format!("* {file}")));
    }
    lines.push(String::new());
    lines.extend(verdict(outcome));
    lines.push(String::new());
    lines.push(
        "A red night is fixed first (label blocks-ci). Written by `cargo xtask night-culprit`; it changes nothing in the repository."
            .to_owned(),
    );
    let title = outcome.pull.as_ref().map_or_else(
        || format!("Night run red on {}", short(&plan.failing)),
        |pull| format!("Night run red: #{} {}", pull.number, pull.title),
    );
    (title, lines.join("\n"))
}

/// Runs a sub-command (`plan`, `bisect`, `issue`).
///
/// # Errors
///
/// Fails on a wrong command line or a failing step.
pub fn run(args: &[String]) -> Result<Option<String>, Vec<String>> {
    steps::run(&shell::System, args).map_err(|error| vec![error])
}

#[cfg(test)]
mod tests;
