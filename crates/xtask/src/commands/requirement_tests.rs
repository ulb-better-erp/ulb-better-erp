//! `cargo xtask requirement-tests`: every acceptance criterion of the
//! release has a test that names it with `// req: ID.n`
//! (`crate::requirement_tests`). Reads the list of tracked files; the OKF
//! pages and the Rust, Playwright and Vitest sources come from it. Prints the
//! counts of tested criteria, gaps and deferred ones.

use crate::{print, read_file, requirement_tests};

pub const USAGE: &str = "<files.txt>";

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the convention is lower-case extensions"
)]
pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let list = read_file(
        args.first()
            .ok_or_else(|| vec![format!("usage: cargo xtask requirement-tests {USAGE}")])?,
    )?;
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
    let (problems, summary) = requirement_tests::check(&okf, &tests);
    problems.is_empty().then_some(()).ok_or(problems)?;
    print(&format!(
        "release criteria: {} tested, {} gaps; {} deferred to a later release\n",
        summary.tested, summary.gaps, summary.later
    ))
}
