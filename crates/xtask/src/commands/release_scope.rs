//! `cargo xtask release-scope <files.txt>`: a release goes only when every
//! criterion and requirement of the release scope on the acceptance pages is
//! `test` (`crate::requirement_coverage::release_gaps`). Run by the release
//! workflow before it prepares a release, and by the CI on the release pull
//! request (it changes `VERSION`), so a gap added in between blocks the merge
//! instead of a half-published release. No row read at all fails too.
//! Previews of `main` (the `:main` image) are no release and need no gate.

use crate::{print, read_file, requirement_coverage, requirement_tests};

pub const USAGE: &str = "<files.txt>";

#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the convention is lower-case extensions"
)]
pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let [list] = args else {
        return Err(vec![format!("usage: cargo xtask release-scope {USAGE}")]);
    };
    let okf = read_file(list)?
        .lines()
        .filter(|path| path.starts_with("okf/requirements/") && path.ends_with(".md"))
        .map(|path| read_file(path).map(|text| (path.to_owned(), text)))
        .collect::<Result<Vec<_>, _>>()?;
    let rows = requirement_tests::ledger(&okf);
    // No row read is no proof: a wrong directory or a broken page fails.
    let scope = rows.iter().filter(|row| row.in_release).count();
    if scope == 0 {
        return Err(vec!["release scope: no row of an acceptance page was read".to_owned()]);
    }
    let gaps = requirement_coverage::release_gaps(&rows);
    gaps.is_empty().then_some(()).ok_or(gaps)?;
    print(&format!("every one of the {scope} rows of the release scope is tested\n"))
}
