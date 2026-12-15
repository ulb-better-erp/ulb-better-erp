//! `cargo xtask okf-index`: the `index.md` of every directory below `okf/`
//! is generated from the front matter of its pages (`crate::okf_index`).
//! With `--write` it writes them; without, it fails on a stale one (CI).
//! Every page must also conform to the pinned OKF version (`crate::okf_format`).

use crate::{okf_format, okf_index, read_file};

pub const USAGE: &str = "<files.txt> [--write]";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let list = read_file(args.first().ok_or_else(|| vec![format!("usage: cargo xtask okf-index {USAGE}")])?)?;
    let files: Vec<(String, String)> = list
        .lines()
        .filter_map(|path| std::fs::read_to_string(path).ok().map(|text| (path.to_owned(), text)))
        .collect();
    let nonconforming = okf_format::check(&files);
    if !nonconforming.is_empty() {
        return Err(nonconforming);
    }
    let stale = okf_index::stale(&files)?;
    okf_index::apply(args.get(1).map(String::as_str), &stale, |path, text| {
        std::fs::write(path, text).map_err(|error| format!("{path}: {error}"))
    })
}
