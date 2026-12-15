//! `cargo xtask requirement-trace`: every requirement ID of the OKF has one
//! row in `okf/requirements/trace.md` that names an issue or an OKF page
//! (`crate::requirement_trace`). Reads the list of tracked OKF files.

use crate::{read_file, requirement_trace};

pub const USAGE: &str = "<okf-files.txt>";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let list = read_file(
        args.first()
            .ok_or_else(|| vec![format!("usage: cargo xtask requirement-trace {USAGE}")])?,
    )?;
    let files: Vec<(String, String)> = list
        .lines()
        .filter_map(|path| std::fs::read_to_string(path).ok().map(|text| (path.to_owned(), text)))
        .collect();
    let problems = requirement_trace::check(&files);
    problems.is_empty().then_some(()).ok_or(problems)
}
