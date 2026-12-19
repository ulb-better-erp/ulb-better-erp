//! `cargo xtask requirement-tests`: every acceptance criterion of the
//! release has a test tagged with it and the fingerprint of its wording
//! (`@WI-07.1:3f9a`, `fn name_req_wi_07_1_3f9a`; `crate::requirement_tests`). Reads the list of tracked files; the OKF
//! pages and the Rust, Playwright and Vitest sources come from it. Prints the
//! coverage per requirement group (`crate::requirement_coverage`).
//!
//! `--closed <numbers.txt>` (one closed issue number per line) fails a gap
//! that names a closed issue; `--log <subjects.txt>` (`git log --format=%s`
//! of main) fails a whole-requirement gap of an issue with merged code
//! (split it into criteria) and warns about its gap criteria; `--gaps` lists the
//! open gaps per issue; `--tags` prints the current tag of every criterion.

use std::collections::BTreeSet;

use crate::{print, read_file, requirement_coverage, requirement_tests};
// The review of each requirement's split into aspects (`x-ulb-aspects`).
use crate::requirement_aspects;

pub const USAGE: &str = "<files.txt> [--closed <numbers.txt>] [--log <subjects.txt>] [--gaps] [--tags]";

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the convention is lower-case extensions"
)]
pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let usage = || vec![format!("usage: cargo xtask requirement-tests {USAGE}")];
    let value = |flag: &str| -> Result<Option<String>, Vec<String>> {
        match args.iter().position(|arg| arg == flag) {
            None => Ok(None),
            Some(index) => read_file(args.get(index + 1).ok_or_else(usage)?).map(Some),
        }
    };
    let list = read_file(args.first().ok_or_else(usage)?)?;
    let read = |keep: &dyn Fn(&str) -> bool| -> Vec<(String, String)> {
        list.lines()
            .filter(|path| keep(path))
            .filter_map(|path| std::fs::read_to_string(path).ok().map(|text| (path.to_owned(), text)))
            .collect()
    };
    let okf = read(&|path| path.starts_with("okf/") && path.ends_with(".md"));
    let tests = read(&|path| {
        path.ends_with(".rs")
            || (path.starts_with("e2e/") && path.ends_with(".ts"))
            || (path.starts_with("resources/js/") && (path.ends_with(".test.ts") || path.ends_with(".test.tsx")))
    });
    let rows = requirement_tests::ledger(&okf);
    if args.iter().any(|arg| arg == "--tags") {
        return print(&requirement_tests::tags(&rows));
    }
    let (mut problems, summary) = requirement_tests::check(&okf, &tests);
    problems.extend(requirement_aspects::check(&okf));
    if let Some(text) = value("--closed")? {
        let closed: BTreeSet<u64> = text.lines().filter_map(|line| line.trim().parse().ok()).collect();
        problems.extend(requirement_coverage::closed_gaps(&rows, &closed));
    }
    let built = value("--log")?.map(|text| requirement_coverage::built_issues(&text));
    if let Some(built) = &built {
        problems.extend(requirement_coverage::unsplit_built(&rows, built));
    }
    problems.is_empty().then_some(()).ok_or(problems)?;
    for warning in built.iter().flat_map(|built| requirement_coverage::built_gaps(&rows, built)) {
        print(&format!("warning: {warning}\n"))?;
    }
    print(&requirement_coverage::report(&rows, args.iter().any(|arg| arg == "--gaps")))?;
    print(&format!(
        "release criteria: {} tested, {} gaps; {} deferred to a later release\n",
        summary.tested, summary.gaps, summary.later
    ))
}
