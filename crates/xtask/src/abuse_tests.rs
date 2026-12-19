//! `cargo xtask abuse-tests`: every "Abuse potential" section of an OKF page
//! is complete, and every test its tables name exists.
//!
//! Found 2026-12-09 with the closing package of bundle `core` (#5): an
//! acceptance criterion of every bundle is "the bundle's OKF page has a
//! completed Abuse potential section", but nothing checked it, and a renamed
//! test left the table pointing at nothing. Rules, for the lines from a
//! heading `# Abuse potential` to the next level-one heading:
//!
//! * the placeholder "To be completed" is gone;
//! * in a table with a column `Test`, every row names a test: backticked
//!   test function names (a `fn` in a tracked Rust file), backticked tracked
//!   paths (`tests/roles.rs`), or `Open, #N` for a risk not answered yet.
//!
//! Found 2026-12-11 with the closing package of bundle `gitlab-sync` (#17):
//! the rules above check only pages that have the section, so a bundle
//! whose page lacks it, or that has no page, passed. Now every bundle crate
//! `crates/bundles/<key>/` needs `okf/architecture/<key>.md` with a
//! `# Abuse potential` section ([`bundle_pages`]).

use std::collections::BTreeSet;

use crate::requirement_tests::rust_tag;

/// Lines of the abuse sections of `text`: (1-based line number, line).
fn abuse_sections(text: &str) -> Vec<(usize, &str)> {
    let mut inside = false;
    let mut lines = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.starts_with("# ") {
            inside = line.starts_with("# Abuse potential");
            continue;
        }
        if inside {
            lines.push((index + 1, line));
        }
    }
    lines
}

/// The cells of a Markdown table row, trimmed; `None` for other lines.
fn cells(line: &str) -> Option<Vec<&str>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.split('|').map(str::trim).collect())
}

/// The texts between backticks in `cell`.
fn backticked(cell: &str) -> Vec<&str> {
    cell.split('`').skip(1).step_by(2).collect()
}

/// Whether `cell` says the risk is open with its issue: `Open, #N`.
fn is_open(cell: &str) -> bool {
    cell.strip_prefix("Open, #")
        .is_some_and(|rest| rest.chars().next().is_some_and(|ch| ch.is_ascii_digit()))
}

/// The names of the functions declared in `text` (`fn name`). A test
/// tagged with its requirement criterion (`fn name_req_wi_07_1`,
/// `crate::requirement_tests`) is known by its name without the tag too,
/// so that a page naming it stays valid when the tag changes.
#[must_use]
pub fn functions(text: &str) -> BTreeSet<String> {
    text.split("fn ")
        .skip(1)
        .filter_map(|rest| {
            let name: String = rest
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .collect();
            (!name.is_empty()).then_some(name)
        })
        .flat_map(|name| {
            let untagged = rust_tag(&name)
                .and(name.rsplit_once("_req_"))
                .map(|(untagged, _)| untagged.to_owned());
            std::iter::once(name).chain(untagged)
        })
        .collect()
}

/// One line per problem in the abuse sections of the `pages` (path and
/// text), given the tracked `paths` and the `functions` of the Rust files.
#[must_use]
pub fn check(pages: &[(String, String)], paths: &BTreeSet<String>, functions: &BTreeSet<String>) -> Vec<String> {
    let mut problems = Vec::new();
    for (page, text) in pages {
        let mut test_column = None;
        let mut ids = BTreeSet::new();
        for (number, line) in abuse_sections(text) {
            if line.contains("To be completed") {
                problems.push(format!("{page}:{number}: the abuse section is not completed"));
            }
            let Some(row) = cells(line) else {
                test_column = None;
                continue;
            };
            if row.iter().all(|cell| cell.chars().all(|ch| ch == '-' || ch == ':')) {
                continue;
            }
            let Some(column) = test_column else {
                test_column = Some(row.iter().position(|cell| *cell == "Test"));
                continue;
            };
            // A row's ID names one risk in reviews and logs: never twice on a page.
            if column.is_some() && !ids.insert(row[0]) {
                problems.push(format!("{page}:{number}: the row ID `{}` is used twice", row[0]));
            }
            let Some(cell) = column.and_then(|column| row.get(column)) else {
                continue;
            };
            let names = backticked(cell);
            if names.is_empty() && !is_open(cell) {
                problems.push(format!(
                    "{page}:{number}: the row names no test; name it in backticks or write `Open, #N`"
                ));
            }
            for name in names {
                let known = if name.contains('/') {
                    paths.contains(name)
                } else {
                    functions.contains(name)
                };
                if !known {
                    problems.push(format!(
                        "{page}:{number}: `{name}` is neither a test function nor a tracked file"
                    ));
                }
            }
        }
    }
    problems
}

/// Whether a bundle crate's `src/lib.rs` is a declared stub: comments and
/// blank lines only (`okf/ops/bundles.md`, declared ahead). A stub has no
/// commands yet, so it needs no page; its first slice brings one.
#[must_use]
pub fn is_stub(lib_rs: &str) -> bool {
    lib_rs
        .lines()
        .all(|line| line.trim().is_empty() || line.trim_start().starts_with("//"))
}

/// One line per bundle crate (a tracked `crates/bundles/<key>/Cargo.toml`
/// in `paths`) whose page `okf/architecture/<key>.md` is missing from
/// `pages` or has no `# Abuse potential` section.
#[must_use]
pub fn bundle_pages(paths: &BTreeSet<String>, pages: &[(String, String)]) -> Vec<String> {
    let mut problems = Vec::new();
    for path in paths {
        let Some(key) = path
            .strip_prefix("crates/bundles/")
            .and_then(|rest| rest.strip_suffix("/Cargo.toml"))
            .filter(|key| !key.contains('/'))
        else {
            continue;
        };
        let page = format!("okf/architecture/{key}.md");
        match pages.iter().find(|(name, _)| *name == page) {
            None => problems.push(format!("bundle `{key}` has no page {page}")),
            Some((_, text)) if !text.lines().any(|line| line.starts_with("# Abuse potential")) => {
                problems.push(format!("{page}: bundle `{key}` has no `# Abuse potential` section"));
            }
            Some(_) => {}
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    fn run(text: &str) -> Vec<String> {
        check(
            &[("okf/page.md".to_owned(), text.to_owned())],
            &set(&["tests/roles.rs"]),
            &set(&["a_test", "other_test"]),
        )
    }

    const HEAD: &str = "# Abuse potential [V]\n\n| # | Risk | Test |\n|---|---|---|\n";

    #[test]
    fn a_comment_only_lib_is_a_stub() {
        assert!(is_stub("//! Bundle `x`: declared ahead.\n\n// more\n"));
        assert!(!is_stub("//! Bundle `x`.\npub fn f() {}\n"));
    }

    #[test]
    fn named_tests_files_and_open_issues_pass() {
        let text = format!(
            "{HEAD}| R1 | x | `a_test`, `other_test` |\n| R2 | y | all of `tests/roles.rs` |\n| R3 | z | Open, #216 |\n"
        );
        assert_eq!(run(&text), Vec::<String>::new());
    }

    #[test]
    fn a_missing_test_or_file_is_found() {
        let text = format!("{HEAD}| R1 | x | `gone_test` |\n| R2 | y | `tests/gone.rs` |\n");
        assert_eq!(
            run(&text),
            [
                "okf/page.md:5: `gone_test` is neither a test function nor a tracked file",
                "okf/page.md:6: `tests/gone.rs` is neither a test function nor a tracked file",
            ]
        );
    }

    #[test]
    fn a_row_id_used_twice_on_a_page_is_found() {
        let text = format!("{HEAD}| R1 | x | `a_test` |\n| R2 | y | `a_test` |\n| R1 | z | `other_test` |\n");
        assert_eq!(run(&text), ["okf/page.md:7: the row ID `R1` is used twice"]);
        // The same ID on two pages is two risks.
        let pages = [
            ("okf/a.md".to_owned(), format!("{HEAD}| R1 | x | `a_test` |\n")),
            ("okf/b.md".to_owned(), format!("{HEAD}| R1 | x | `a_test` |\n")),
        ];
        assert_eq!(check(&pages, &set(&[]), &set(&["a_test"])), Vec::<String>::new());
    }

    #[test]
    fn a_row_without_a_test_is_found() {
        let text = format!("{HEAD}| R1 | x | later |\n| R2 | y | Open, #x |\n| R3 | z | |\n");
        let problems = run(&text);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].starts_with("okf/page.md:5: the row names no test"));
        assert!(problems[2].starts_with("okf/page.md:7: "));
    }

    #[test]
    fn the_placeholder_is_found_only_inside_the_section() {
        let text = "# Other\n\nTo be completed.\n\n# Abuse potential\n\n[V] To be completed on the page.\n\n# Next\n\nTo be completed.\n";
        assert_eq!(run(text), ["okf/page.md:7: the abuse section is not completed"]);
    }

    #[test]
    fn tables_without_a_test_column_and_other_sections_are_not_checked() {
        let text = "# Red-team\n\n| # | Test |\n|---|---|\n| R1 | none |\n\n# Abuse potential\n\n| # | Risk | Answer |\n|---|---|---|\n| R1 | x | y |\n\nText `no_test` | here.\n";
        assert_eq!(run(text), Vec::<String>::new());
    }

    #[test]
    fn a_second_table_reads_its_own_header() {
        let text = format!("{HEAD}| R1 | x | `a_test` |\n\n| Risk | Answer |\n|---|---|\n| y | z |\n");
        assert_eq!(run(&text), Vec::<String>::new());
    }

    #[test]
    fn functions_are_read_from_rust_text() {
        assert_eq!(
            functions("async fn a_test(app: App) {}\npub fn b<T>() {}\nfn \n// fn c_d\n"),
            set(&["a_test", "b", "c_d"])
        );
    }

    #[test]
    fn a_test_tagged_with_its_criterion_is_known_without_the_tag_too() {
        assert_eq!(
            functions("fn a_test_req_wi_07_1() {}\nfn b__c() {}\nfn d_req_wi_07() {}\n"),
            set(&["a_test_req_wi_07_1", "a_test", "b__c", "d_req_wi_07"])
        );
    }

    #[test]
    fn every_bundle_crate_has_a_page_with_an_abuse_section() {
        let paths = set(&[
            "crates/bundles/chat/Cargo.toml",
            "crates/bundles/files/Cargo.toml",
            "crates/bundles/mail/Cargo.toml",
            "crates/bundles/chat/src/lib.rs",
            "crates/bundles/chat/sub/Cargo.toml",
            "crates/core/Cargo.toml",
        ]);
        let pages = [
            (
                "okf/architecture/chat.md".to_owned(),
                "# Chat\n\n# Abuse potential [D]\n".to_owned(),
            ),
            (
                "okf/architecture/files.md".to_owned(),
                "# Files\n\nAbuse potential later.\n".to_owned(),
            ),
        ];
        assert_eq!(
            bundle_pages(&paths, &pages),
            [
                "okf/architecture/files.md: bundle `files` has no `# Abuse potential` section",
                "bundle `mail` has no page okf/architecture/mail.md",
            ]
        );
    }
}
