//! `cargo xtask extension-points`: every `inventory::collect!` type has a
//! registration outside the tests, or waits in `extension-points.txt` with
//! its reason (`crate::extension_points`). Reads the list of tracked files.

use crate::{extension_points, read_file};

pub const USAGE: &str = "<files.txt>";

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the convention is lower-case extensions"
)]
pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let list = read_file(
        args.first()
            .ok_or_else(|| vec![format!("usage: cargo xtask extension-points {USAGE}")])?,
    )?;
    let sources: Vec<(String, String)> = list
        .lines()
        .filter(|path| path.ends_with(".rs") && !path.starts_with("crates/xtask/"))
        .filter_map(|path| std::fs::read_to_string(path).ok().map(|text| (path.to_owned(), text)))
        .collect();
    let problems = extension_points::check(&sources, &read_file("extension-points.txt")?);
    problems.is_empty().then_some(()).ok_or(problems)
}
