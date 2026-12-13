//! The steps of `cargo xtask night-culprit` over a [`Host`]: which commit
//! misses its floors, the issue, the sub-commands. All decisions live here
//! and are tested with a fake host; `shell.rs` only starts the programs.

use super::{Outcome, Plan, Rest, bisect, issue_text, plan, pull_of};
use crate::mutation;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const USAGE: &str = "usage: cargo xtask night-culprit <plan <run-id> | bisect <plan.json> | issue <result.json>>";

/// The programs and files the search uses.
pub trait Host {
    /// Output of `gh <args>`.
    ///
    /// # Errors
    ///
    /// Fails when gh cannot start or exits with an error.
    fn gh(&self, args: &[&str]) -> Result<Vec<u8>, String>;
    /// Whether `git checkout --detach <commit>` succeeded.
    fn checkout(&self, commit: &str) -> bool;
    /// Exit code of `cargo mutants` over `files`, its report under `out`.
    fn mutants(&self, files: &[String], out: &Path) -> Option<i32>;
    /// A file, or none when it cannot be read.
    fn read(&self, path: &Path) -> Option<String> {
        std::fs::read_to_string(path).ok()
    }
    /// An environment variable.
    fn env(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
    /// The folder for the mutants report.
    fn scratch(&self) -> PathBuf {
        std::env::temp_dir().join("night-culprit-mutants")
    }
}

/// The REST API through `gh api`.
struct Api<'a>(&'a dyn Host);

impl Rest for Api<'_> {
    fn get(&self, path: &str) -> Result<Value, String> {
        serde_json::from_slice(&self.0.gh(&["api", path])?).map_err(|error| format!("gh api {path}: {error}"))
    }

    fn text(&self, path: &str) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.0.gh(&["api", path])?).into_owned())
    }
}

/// Whether the plan's files miss their floor at `commit` (the checkout moves
/// there). Anything that keeps the check from running counts as bad, so the
/// search never blames a later commit for an earlier break.
pub fn fails_at(host: &dyn Host, commit: &str, found: &Plan) -> bool {
    if !host.checkout(commit) {
        return true;
    }
    let out = host.scratch();
    // Exit 2 means missed mutants: judged by the floors below.
    if !matches!(host.mutants(&found.files, &out), Some(0 | 2)) {
        return true;
    }
    let report = host
        .read(&out.join("mutants.out/outcomes.json"))
        .and_then(|text| serde_json::from_str::<Value>(&text).ok());
    let floors = host
        .read(Path::new("mutation-floors.txt"))
        .and_then(|text| mutation::parse_floors(&text).ok());
    let (Some(report), Some(floors)) = (report, floors) else {
        return true;
    };
    let Ok(files) = mutation::tally(&report) else {
        return true;
    };
    let named: BTreeMap<_, _> = files
        .into_iter()
        .filter(|(file, _)| found.files.contains(file))
        .collect();
    !mutation::check(&named, &floors).is_empty()
}

/// Opens the issue of the search, or replaces the one that is open.
///
/// # Errors
///
/// Fails when a gh call fails.
pub fn publish(host: &dyn Host, repo: &str, outcome: &Outcome) -> Result<(), String> {
    let (title, body) = issue_text(outcome);
    let open = Api(host).get(&format!("repos/{repo}/issues?state=open&per_page=100"))?;
    let number = open.as_array().and_then(|issues| {
        issues
            .iter()
            .find(|issue| issue["body"].as_str().is_some_and(|text| text.contains(super::MARKER)))
            .and_then(|issue| issue["number"].as_u64())
    });
    let title = format!("title={title}");
    let body = format!("body={body}");
    let (method, path) = match number {
        Some(number) => ("PATCH", format!("repos/{repo}/issues/{number}")),
        None => ("POST", format!("repos/{repo}/issues")),
    };
    let mut args = vec!["api", "-X", method, &path, "-f", &title, "-f", &body];
    if number.is_none() {
        args.extend(["-f", "labels[]=blocks-ci"]);
    }
    host.gh(&args).map(|_| ())
}

fn read_json<T: serde::de::DeserializeOwned>(host: &dyn Host, path: &str) -> Result<T, String> {
    let text = host
        .read(Path::new(path))
        .ok_or_else(|| format!("{path}: cannot read"))?;
    serde_json::from_str(&text).map_err(|error| format!("{path}: {error}"))
}

/// The output line of a sub-command: `value` as JSON.
fn output(value: &impl serde::Serialize) -> Result<Option<String>, String> {
    serde_json::to_string(value)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn repo(host: &dyn Host) -> Result<String, String> {
    host.env("GITHUB_REPOSITORY")
        .ok_or_else(|| "GITHUB_REPOSITORY is not set".to_owned())
}

/// Runs a sub-command (`plan`, `bisect`, `issue`); returns the line to
/// print, if any (`plan` and `bisect` print their result as JSON).
///
/// # Errors
///
/// Fails on a wrong command line or a failing step.
pub fn run(host: &dyn Host, args: &[String]) -> Result<Option<String>, String> {
    match (args.first().map(String::as_str), args.get(1)) {
        (Some("plan"), Some(run_id)) => output(&plan(&Api(host), &repo(host)?, run_id)?),
        (Some("bisect"), Some(path)) => {
            let found: Plan = read_json(host, path)?;
            let (culprit, steps) = if found.files.is_empty() {
                (None, Vec::new())
            } else {
                bisect(&found.commits, |commit| fails_at(host, commit, &found))
            };
            let repo = repo(host)?;
            let pull = culprit.as_deref().and_then(|commit| pull_of(&Api(host), &repo, commit));
            output(&Outcome {
                plan: found,
                culprit,
                steps,
                pull,
            })
        }
        (Some("issue"), Some(path)) => publish(host, &repo(host)?, &read_json(host, path)?).map(|()| None),
        _ => Err(USAGE.to_owned()),
    }
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
