//! An advisory check asks a database that changes while `main` does not: it
//! can turn every pull request red overnight (serde 1.0.229 on 2026-12-08,
//! es-toolkit 1.52.0 on 2026-12-22, #1030). So every tool that `ci.yml` asks
//! for advisories is also asked daily on `main` by `dependencies.yml`, which
//! opens the `blocks-ci` issue before the pull requests fail.

use std::fs;
use std::path::Path;

/// Commands that look up advisories. A new tool in `ci.yml` gets a line here.
const TOOLS: [&str; 8] = [
    "cargo deny check",
    "cargo audit",
    "npm audit",
    "pnpm audit",
    "\"$TRIVY\" fs",
    "osv-scanner",
    "grype",
    "pip-audit",
];

/// The command lines of a workflow, without comments and quoted messages.
fn commands(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(|line| line.trim().trim_start_matches("- run: "))
        .filter(|line| !line.starts_with('#') && !line.starts_with("printf") && !line.starts_with("echo"))
        .filter(|line| !line.starts_with("- name:"))
}

/// The tools `ci` runs and `daily` does not.
fn missing(ci: &str, daily: &str) -> Vec<&'static str> {
    TOOLS
        .into_iter()
        .filter(|tool| commands(ci).any(|line| line.contains(tool)))
        .filter(|tool| !commands(daily).any(|line| line.contains(tool)))
        .collect()
}

#[test]
fn every_advisory_check_of_the_ci_also_runs_daily_on_main() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let ci = fs::read_to_string(folder.join("ci.yml")).expect("ci.yml");
    let daily = fs::read_to_string(folder.join("dependencies.yml")).expect("dependencies.yml");
    assert_eq!(missing(&ci, &daily), Vec::<&str>::new());
    assert!(
        missing(&ci, "").len() >= 3,
        "the CI's advisory checks are not recognised"
    );
}

#[test]
fn a_tool_only_named_in_a_message_or_comment_does_not_count_as_run() {
    let ci = "- run: npm audit --audit-level=high";
    assert_eq!(
        missing(ci, "# npm audit\nprintf 'npm audit fix'\n- name: npm audit"),
        vec!["npm audit"]
    );
    assert_eq!(
        missing(ci, "npm audit --audit-level=high 2>&1 | tee npm.log"),
        Vec::<&str>::new()
    );
}
