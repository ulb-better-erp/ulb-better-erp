//! Every extension point has a registration in the application, or names
//! why it waits.
//!
//! Found 2026-12-14 while linking every release criterion to a test: the
//! mail-gateway (#41) hands incoming mail to every registered
//! `InboundSubscriber`, the tickets page said tickets come "from mail and
//! portal", and both issues were closed, yet no bundle registered a
//! subscriber. A request by mail never became a ticket (#389), and nothing
//! noticed, because each side was tested on its own with test registrations.
//!
//! An extension point is a type collected with `inventory::collect!(T)`. It
//! is used when some code outside the tests (`tests/`, `*_tests.rs`, the
//! part of a file after `#[cfg(test)]`, comments) registers one with
//! `inventory::submit!`. An unused extension point must be listed in
//! `extension-points.txt` as `unused <Type> <reason>`, the reason naming the
//! issue that fills it or why it may stay empty. A listed type that is used
//! now, or that is no extension point, fails too, so the list only shrinks.
//! Lines starting with `#` are comments.

use std::collections::{BTreeMap, BTreeSet};

/// Problems for the Rust `sources` (path and text) and the text of
/// `extension-points.txt`.
#[must_use]
pub fn check(sources: &[(String, String)], list: &str) -> Vec<String> {
    let mut points: BTreeMap<String, String> = BTreeMap::new();
    let mut used: BTreeSet<String> = BTreeSet::new();
    for (path, text) in sources {
        let code = code_lines(text);
        for name in collected(&code) {
            points.entry(name).or_insert_with(|| path.clone());
        }
        if !is_test_file(path) {
            used.extend(submitted(&code_before_tests(&code)));
        }
    }
    let (mut problems, listed) = check_list(list, &points, &used);
    for (name, path) in &points {
        if !used.contains(name) && !listed.contains(name) {
            problems.push(format!(
                "{path}: nothing outside the tests registers the extension point {name}; register one or list it in extension-points.txt with its issue"
            ));
        }
    }
    problems
}

/// Problems of the lines of `extension-points.txt` and the types it lists.
fn check_list(
    list: &str,
    points: &BTreeMap<String, String>,
    used: &BTreeSet<String>,
) -> (Vec<String>, BTreeSet<String>) {
    let mut problems = Vec::new();
    let mut listed = BTreeSet::new();
    for (number, line) in list.lines().enumerate() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        let place = format!("extension-points.txt:{}", number + 1);
        match line.split_whitespace().collect::<Vec<_>>().as_slice() {
            [] => {}
            ["unused", name, _reason, ..] => {
                if !listed.insert((*name).to_owned()) {
                    problems.push(format!("{place}: {name} is listed twice"));
                } else if !points.contains_key(*name) {
                    problems.push(format!("{place}: {name} is no extension point (inventory::collect!)"));
                } else if used.contains(*name) {
                    problems.push(format!("{place}: {name} has a registration now, remove the line"));
                }
            }
            _ => problems.push(format!("{place}: expected `unused <Type> <reason>`")),
        }
    }
    (problems, listed)
}

/// Whether `path` holds only tests.
fn is_test_file(path: &str) -> bool {
    path.starts_with("tests/") || path.contains("/tests/") || path.ends_with("_tests.rs")
}

/// The lines of `text` without comment lines.
fn code_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect()
}

/// The code lines before the first `#[cfg(test)]`.
fn code_before_tests<'a>(code: &[&'a str]) -> Vec<&'a str> {
    code.iter()
        .take_while(|line| line.trim() != "#[cfg(test)]")
        .copied()
        .collect()
}

/// The types of `inventory::collect!(T)`.
fn collected(code: &[&str]) -> Vec<String> {
    code.iter()
        .filter_map(|line| line.split("inventory::collect!(").nth(1))
        .filter_map(|rest| rest.split(')').next())
        .map(|name| last_segment(name.trim()).to_owned())
        .filter(|name| !name.is_empty())
        .collect()
}

/// The types registered with `submit!` (any path, braces or parentheses).
fn submitted(code: &[&str]) -> Vec<String> {
    let text = code.join("\n");
    text.split("submit!")
        .skip(1)
        .filter_map(|rest| {
            let rest = rest.trim_start().strip_prefix(['{', '('])?.trim_start();
            let path: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '$'))
                .collect();
            let name = last_segment(&path);
            name.starts_with(|c: char| c.is_ascii_uppercase())
                .then(|| name.to_owned())
        })
        .collect()
}

/// `b` of `a::b`.
fn last_segment(path: &str) -> &str {
    path.rsplit("::").next().unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str, text: &str) -> (String, String) {
        (path.to_owned(), text.to_owned())
    }

    const POINT: &str = "pub struct Hook { pub name: &'static str }\ninventory::collect!(Hook);\n";

    #[test]
    fn a_registered_point_passes_in_every_spelling() {
        for registration in [
            "inventory::submit! { Hook { name: \"a\" } }",
            "inventory::submit! {\n    crate::hooks::Hook { name: \"a\" }\n}",
            "submit!(Hook { name: \"a\" });",
            "inventory::submit! { $crate::Hook { name: \"a\" } }",
        ] {
            let sources = vec![file("src/hooks.rs", POINT), file("src/user.rs", registration)];
            assert_eq!(check(&sources, ""), Vec::<String>::new(), "{registration}");
        }
    }

    #[test]
    fn a_point_registered_only_in_tests_or_comments_is_unused() {
        let unused = "src/hooks.rs: nothing outside the tests registers the extension point Hook; register one or list it in extension-points.txt with its issue";
        for (path, text) in [
            ("tests/hooks.rs", "inventory::submit! { Hook { name: \"a\" } }"),
            ("src/hooks_tests.rs", "inventory::submit! { Hook { name: \"a\" } }"),
            ("crates/x/tests/run.rs", "inventory::submit! { Hook { name: \"a\" } }"),
            (
                "src/user.rs",
                "fn a() {}\n#[cfg(test)]\nmod tests {\n    inventory::submit! { Hook { name: \"a\" } }\n}",
            ),
            (
                "src/user.rs",
                "//! inventory::submit! { Hook { name: \"a\" } }\n/// submit! { Hook {} }",
            ),
        ] {
            let sources = vec![file("src/hooks.rs", POINT), file(path, text)];
            assert_eq!(check(&sources, ""), [unused], "{path}");
        }
    }

    #[test]
    fn an_unused_point_may_wait_with_a_reason() {
        let sources = vec![file("src/hooks.rs", POINT)];
        let list = "# comment\n\nunused Hook #12 the first user comes with the bundle x\n";
        assert_eq!(check(&sources, list), Vec::<String>::new());
    }

    #[test]
    fn the_list_only_shrinks_and_names_only_points() {
        let sources = vec![
            file("src/hooks.rs", POINT),
            file("src/user.rs", "inventory::submit! { Hook { name: \"a\" } }"),
        ];
        let list = "unused Hook #1 x\nunused Other #2 y\nunused Other #2 y\nunused Hook\nwaiting Hook #1\n";
        assert_eq!(
            check(&sources, list),
            [
                "extension-points.txt:1: Hook has a registration now, remove the line",
                "extension-points.txt:2: Other is no extension point (inventory::collect!)",
                "extension-points.txt:3: Other is listed twice",
                "extension-points.txt:4: expected `unused <Type> <reason>`",
                "extension-points.txt:5: expected `unused <Type> <reason>`",
            ]
        );
    }

    #[test]
    fn a_registration_of_another_type_does_not_count() {
        let sources = vec![
            file("src/hooks.rs", POINT),
            file(
                "src/user.rs",
                "inventory::submit! { Hooks { name: \"a\" } }\nsubmit! { lower() }\nsubmit!;",
            ),
        ];
        assert_eq!(check(&sources, "").len(), 1);
    }

    #[test]
    fn collect_and_submit_read_the_last_path_segment() {
        assert_eq!(collected(&["inventory::collect!(crate::a::Hook);", "x"]), ["Hook"]);
        assert_eq!(collected(&["inventory::collect!();"]), Vec::<String>::new());
        assert_eq!(submitted(&["submit! { a::B { } }", "submit!(C {})"]), ["B", "C"]);
        assert!(is_test_file("tests/a.rs"));
        assert!(is_test_file("crates/a/tests/b.rs"));
        assert!(is_test_file("src/a_tests.rs"));
        assert!(!is_test_file("src/tests_helper.rs"));
    }
}
