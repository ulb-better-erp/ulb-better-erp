//! `cargo xtask requirement-results`: every `test` criterion of the release
//! has a tagged test that ran green in this run, and no tagged test ran red
//! (`crate::requirement_results`). Reads the list of tracked files (the
//! acceptance pages come from it) and the reports of the run: a `.json`
//! file is a Playwright JSON report, any other file libtest output of the
//! Rust tests.

use std::collections::BTreeMap;

use crate::{print, read_file, requirement_results, requirement_tests};

pub const USAGE: &str = "<files.txt> <report>...";

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the convention is lower-case extensions"
)]
pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let [list, reports @ ..] = args else {
        return Err(vec![format!("usage: cargo xtask requirement-results {USAGE}")]);
    };
    if reports.is_empty() {
        return Err(vec![format!("usage: cargo xtask requirement-results {USAGE}")]);
    }
    let okf: Vec<(String, String)> = read_file(list)?
        .lines()
        .filter(|path| path.starts_with("okf/requirements/") && path.ends_with(".md"))
        .filter_map(|path| std::fs::read_to_string(path).ok().map(|text| (path.to_owned(), text)))
        .collect();
    let mut runs = BTreeMap::new();
    for report in reports {
        let text = read_file(report)?;
        if report.ends_with(".json") {
            requirement_results::playwright(&text, &mut runs).map_err(|error| vec![format!("{report}: {error}")])?;
        } else {
            requirement_results::libtest(&text, &mut runs);
        }
    }
    let rows = requirement_tests::ledger(&okf);
    let problems = requirement_results::check(&rows, &runs);
    problems.is_empty().then_some(()).ok_or(problems)?;
    let green = runs.values().filter(|runs| runs.green > 0).count();
    print(&format!("{green} criteria proven by tests that ran green\n"))
}
