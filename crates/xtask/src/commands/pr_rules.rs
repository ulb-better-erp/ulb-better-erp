//! `cargo xtask pr-rules`: the pull request rules of the way of working
//! (okf/ops/way-of-working.md):
//!
//! * "Part of #N", never a closing keyword before an issue number, in the
//!   description or in a commit message: an issue closes at acceptance;
//! * documentation (`okf/`) and code in separate pull requests;
//! * in the merge queue at the latest 24 hours after the first commit,
//!   otherwise split; above 1,500 changed lines only a warning;
//! * a commit range that removes lines of an existing test carries the
//!   trailer `Test-change-approved-by: opus-review` (the Opus subagent's
//!   approval).
//!
//! Inputs are files the CI writes, so the check is deterministic:
//! `--body` the description, `--commits` the output of
//! `git log --format='%H%x1f%at%x1f%B%x1e' BASE..HEAD`, `--numstat` of
//! `git diff --numstat BASE HEAD`, `--now` the Unix time of the run,
//! `--branch` the head branch, `--auto-merge` when auto-merge is on.

use crate::pr_rules::{Input, check, parse_commits, parse_numstat};
use crate::read_file;

pub const USAGE: &str = "--body <file> --commits <file> --numstat <file> --now <unix-seconds> --branch <name> [--auto-merge]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let input = parse_args(args)?;
    let findings = check(&input);
    for warning in &findings.warnings {
        crate::print(&format!("::warning::{warning}\n"))?;
    }
    if findings.errors.is_empty() { Ok(()) } else { Err(findings.errors) }
}

fn parse_args(args: &[String]) -> Result<Input, Vec<String>> {
    let usage = || vec![format!("usage: cargo xtask pr-rules {USAGE}")];
    let value = |flag: &str| -> Option<&String> {
        args.iter().position(|arg| arg == flag).and_then(|index| args.get(index + 1))
    };
    let body = read_file(value("--body").ok_or_else(usage)?)?;
    let commits = parse_commits(&read_file(value("--commits").ok_or_else(usage)?)?);
    let changes = parse_numstat(&read_file(value("--numstat").ok_or_else(usage)?)?);
    let now = value("--now")
        .and_then(|now| now.parse().ok())
        .ok_or_else(usage)?;
    let branch = value("--branch").ok_or_else(usage)?.clone();
    let auto_merge = args.iter().any(|arg| arg == "--auto-merge");
    Ok(Input { body, commits, changes, now, branch, auto_merge })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_reads_the_files_and_fails_on_errors() {
        let dir = std::env::temp_dir().join(format!("pr-rules-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| {
            let path = dir.join(name);
            std::fs::write(&path, text).unwrap();
            path.to_string_lossy().into_owned()
        };
        let body = write("body.txt", "Part of #1");
        let commits = write("commits.txt", "abc\u{1f}0\u{1f}feat\u{1e}");
        let numstat = write("numstat.txt", "2000\t0\tsrc/a.rs\n");
        let args = |now: &str, extra: &[&str]| -> Vec<String> {
            let mut args: Vec<String> = [
                "--body", &body, "--commits", &commits, "--numstat", &numstat, "--now", now, "--branch",
                "claude/x",
            ]
            .iter()
            .map(|arg| (*arg).to_owned())
            .collect();
            args.extend(extra.iter().map(|arg| (*arg).to_owned()));
            args
        };
        assert_eq!(run(&args("60", &[])), Ok(()));
        assert!(run(&args("999999", &[])).is_err());
        assert_eq!(run(&args("999999", &["--auto-merge"])), Ok(()));
        assert!(run(&args("not-a-number", &[])).is_err());
        assert!(run(&["--body".to_owned()]).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
