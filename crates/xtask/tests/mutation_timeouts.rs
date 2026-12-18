//! Every cargo-mutants call that mutates sets its own per-mutant timeout
//! (#758). A file of its own, so pull requests that add workflow rules to
//! `workflows.rs` do not collide with it.

use std::fs;
use std::path::Path;

/// The longest a hanging mutant may run, in seconds. cargo-mutants' automatic
/// timeout is 5 x the baseline test time: 1,221 to 1,363 s on 2026-12-18,
/// when 22 endless loops (`+=` -> `-=`) cost 20 minutes each and one shard
/// was cut off at 180 minutes. The slowest test of a mutant that ran to the
/// end (missed) took 294 s and the full baseline 244 s, which varies by
/// 40 % within a day, so the bound leaves room for both.
const MAX_TIMEOUT_SECONDS: u32 = 600;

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

/// The seconds after `--timeout `, if the call passes them.
fn timeout(call: &str) -> Option<u32> {
    let (_, rest) = call.split_once("--timeout ")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// A mutant that loops forever costs its whole per-mutant timeout. Every
/// mutating cargo-mutants call in every workflow passes `--timeout` with at
/// most [`MAX_TIMEOUT_SECONDS`], instead of the automatic multiple of the
/// baseline that grows with the test suite.
#[test]
fn every_mutating_call_bounds_the_time_of_a_hanging_mutant() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    let mut seen = 0;
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        for call in mutating_calls(&text) {
            seen += 1;
            if !timeout(&call).is_some_and(|seconds| (1..=MAX_TIMEOUT_SECONDS).contains(&seconds)) {
                offenders.push(format!(
                    "{}: `{}` needs --timeout <1 to {MAX_TIMEOUT_SECONDS} seconds>",
                    path.display(),
                    call.trim()
                ));
            }
        }
    }
    assert!(seen > 0, "no workflow runs cargo mutants");
    assert_eq!(offenders, Vec::<String>::new());
}

#[test]
fn mutating_calls_join_folded_lines_and_skip_listing() {
    let text = "      run: >-\n          cargo-mutants mutants --workspace\n          --no-shuffle --timeout 600 || x\n      - uses: y\n          cargo mutants --list --workspace\n";
    let calls = mutating_calls(text);
    assert_eq!(calls.len(), 1);
    assert_eq!(timeout(&calls[0]), Some(600));
    assert_eq!(timeout("cargo mutants --workspace"), None);
    assert_eq!(timeout("cargo mutants --timeout-multiplier 2"), None);
}
