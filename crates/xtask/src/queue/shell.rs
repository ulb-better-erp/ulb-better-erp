//! The thin shell around GitHub, git and the clock: no logic of the queue.
//! Excluded from mutation (`.cargo/mutants.toml`) like the entry points; the
//! reading itself is tested in `github.rs` with a fake API.

use super::model::Snapshot;
use super::{BUNDLES_PAGE, clock, gates, github, graph, read, recurring};
use std::path::Path;
use std::process::Command;

/// `gh api <path>`.
#[derive(Debug)]
struct Gh;

impl github::Rest for Gh {
    fn get(&self, path: &str) -> Result<serde_json::Value, String> {
        let output = Command::new("gh")
            .args(["api", path])
            .output()
            .map_err(|error| format!("gh: {error}"))?;
        if !output.status.success() {
            return Err(format!(
                "gh api {path}: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            ));
        }
        serde_json::from_slice(&output.stdout).map_err(|error| format!("gh api {path}: {error}"))
    }
}

fn repo_from_git() -> Result<String, String> {
    let output = Command::new("git")
        .args(["remote", "get-url", "origin"])
        .output()
        .map_err(|error| format!("git: {error}"))?;
    github::repo_of(&String::from_utf8_lossy(&output.stdout))
        .ok_or_else(|| "no GitHub remote `origin`; pass --repo".to_owned())
}

fn now() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    clock::iso(i64::try_from(seconds).unwrap_or(i64::MAX))
}

/// The snapshot of GitHub, the bundle page and the gate files of the checkout.
pub(super) fn snapshot_from_github(repo: Option<String>) -> Result<Snapshot, String> {
    let repo = repo.map_or_else(repo_from_git, Ok)?;
    let owner = repo.split('/').next().unwrap_or_default().to_owned();
    Ok(Snapshot {
        moment: now(),
        issues: github::read_issues(&Gh, &repo, &owner)?,
        pulls: github::read_pulls(&Gh, &repo)?,
        nightly: github::read_nightly(&Gh, &repo),
        owner_waits: super::owner_waits::read(&Gh, &repo),
        branches: github::read_branches(&Gh, &repo)?,
        bundles: graph::parse(&read(BUNDLES_PAGE)?).map_err(|error| format!("{BUNDLES_PAGE}: {error}"))?,
        gates: gates(Path::new(".")),
        recurring: recurring::read(Path::new("."))?,
    })
}
