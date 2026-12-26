//! `--timeout` bounds every cargo command of cargo-mutants, the unmutated
//! baseline included. With the test selection (`mutation-select.sh`) a
//! mutant runs only the programs that execute its function, but the
//! baseline has no mutant and runs every test program of the package. On
//! 2026-12-20 that whole suite outgrew the 600 seconds meant for one
//! mutant, and a merge queue entry failed on "TIMEOUT Unmutated baseline"
//! before any mutant ran (#667). The suite has passed already when the
//! mutants run (job "Rust lint and tests" of the same merge group, and main
//! passed the queue), so a selecting call skips the baseline instead of
//! raising the per-mutant limit. A call that names its test programs
//! (`--cargo-arg=--lib`, `--cargo-arg=--test=x`) runs the same small set in its baseline and may
//! keep it. A file of its own, so pull requests that add workflow rules to
//! `workflows.rs` do not collide with it.

use std::fs;
use std::path::Path;

/// The commands of a workflow that run cargo-mutants on mutants, each with
/// its continuation lines (a `run: >-` block), without listing calls.
fn mutating_calls(text: &str) -> Vec<String> {
    let mut calls = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    for (at, line) in lines.iter().enumerate() {
        let starts = line.contains("cargo mutants ") || line.contains("cargo-mutants mutants ");
        if !starts || line.contains("--list") || line.trim_start().starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        let mut call = (*line).to_owned();
        for next in &lines[at + 1..] {
            let next_indent = next.len() - next.trim_start().len();
            if next.trim().is_empty() || next_indent != indent || next.trim_start().starts_with("- ") {
                break;
            }
            call.push(' ');
            call.push_str(next.trim());
        }
        calls.push(call);
    }
    calls
}

/// What is wrong with one call: a call with `--timeout` that does not name
/// its test programs runs the whole suite as its baseline within that limit.
fn problem(call: &str) -> Option<String> {
    let names_programs = call.contains(" --cargo-arg=--lib") || call.contains(" --cargo-arg=--test=");
    let skips = call.contains("--baseline skip") || call.contains("--baseline=skip");
    (call.contains("--timeout ") && !names_programs && !skips)
        .then(|| format!("`{}` needs --baseline skip", call.trim()))
}

#[test]
fn no_baseline_runs_the_whole_suite_within_the_per_mutant_timeout() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    let mut skipping = 0;
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        for call in mutating_calls(&text) {
            match problem(&call) {
                Some(problem) => offenders.push(format!("{}: {problem}", path.display())),
                None if call.contains("--baseline") => skipping += 1,
                None => {}
            }
        }
    }
    assert!(skipping >= 2, "the queue and the nightly shards skip the baseline");
    assert_eq!(offenders, Vec::<String>::new());
}

/// Whether a call names its test programs behind ` -- `. cargo-mutants hands
/// those arguments only to the test run, not to the build before it.
fn builds_every_program(call: &str) -> bool {
    call.split_once(" -- ").is_some_and(|(_, arguments)| {
        arguments
            .split_whitespace()
            .any(|word| ["--lib", "--bin", "--bins", "--test"].contains(&word.split('=').next().unwrap_or_default()))
    })
}

/// The V3 job named its three programs behind ` -- `, so every mutant still
/// linked all 124 test programs: 157 seconds each, and the job came near its
/// timeout (#1101). A call that names programs does it with `--cargo-arg`,
/// which reaches the build too.
#[test]
fn a_call_that_names_its_programs_builds_only_those() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    let mut seen = 0;
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        for call in mutating_calls(&text) {
            seen += 1;
            if builds_every_program(&call) {
                offenders.push(format!("{}: `{}`", path.display(), call.trim()));
            }
        }
    }
    assert!(seen >= 3, "the queue, the nightly shards and the V3 job mutate");
    assert_eq!(offenders, Vec::<String>::new());
    assert!(builds_every_program(
        "cargo mutants --file x -- --lib --test zones_v3 || y"
    ));
    assert!(builds_every_program("cargo mutants --file x -- --test=zones_v3"));
    assert!(!builds_every_program(
        "cargo mutants --file x --cargo-arg=--test=zones_v3 || y"
    ));
    assert!(!builds_every_program("cargo mutants --file x -- --no-fail-fast"));
}

#[test]
fn problem_spares_named_programs_and_skipped_baselines() {
    assert!(problem("cargo-mutants mutants --in-diff d --timeout 600").is_some());
    assert!(problem("cargo-mutants mutants --in-diff d --timeout 600 --baseline skip").is_none());
    assert!(problem("cargo mutants --file x --timeout 600 --cargo-arg=--lib --cargo-arg=--test=zones_v3").is_none());
    assert!(problem("cargo mutants --file x").is_none());
    let calls = mutating_calls(
        "      run: >-\n          cargo-mutants mutants --workspace --timeout 600\n          --baseline skip || x\n",
    );
    assert_eq!(calls.len(), 1);
    assert!(problem(&calls[0]).is_none());
}
