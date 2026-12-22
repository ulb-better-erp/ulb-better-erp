//! A page never names a prop the shell shares (#1014).
//! Found 2026-12-22 (#1014): `GET /bi` rendered its own `spaces` (the spaces
//! a person may build dashboards in), which replaced the shared `spaces` of
//! the navigation, so spaces vanished from the "Räume" list on that page only.
//! A page prop of the same name wins over the shared one without any error.
//! This test reads the shared keys from the middleware and every `props!`
//! of every other source file, so it holds for pages and shared props that
//! do not exist yet.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const SHARED_IN: &str = "src/http/middleware/handle_inertia_requests.rs";

/// The keys at the top level of every `props! { key => value, ... }` in
/// `source`. Keys inside nested braces, brackets or parentheses (a `json!`
/// value, a closure, a match) are values, not props.
fn prop_keys(source: &str) -> BTreeSet<String> {
    // Line comments go first: one may hold a `=>` or a brace.
    let source: String = source
        .lines()
        .map(|line| line.find("//").map_or(line, |at| &line[..at]))
        .collect::<Vec<_>>()
        .join("\n");
    let mut keys = BTreeSet::new();
    let mut rest = source.as_str();
    while let Some(start) = rest.find("props!") {
        rest = &rest[start + "props!".len()..];
        let Some(body) = rest.trim_start().strip_prefix('{') else {
            continue;
        };
        let mut depth = 1usize;
        // The text of the current entry before its `=>`, at the top level.
        let mut before_arrow = Some(String::new());
        let mut chars = body.chars().peekable();
        while let Some(char) = chars.next() {
            match char {
                '{' | '(' | '[' => depth += 1,
                '}' | ')' | ']' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                ',' if depth == 1 => before_arrow = Some(String::new()),
                '=' if depth == 1 && chars.peek() == Some(&'>') => {
                    if let Some(text) = before_arrow.take() {
                        let key = text.trim();
                        if !key.is_empty() && key.chars().all(|char| char.is_alphanumeric() || char == '_') {
                            keys.insert(key.to_owned());
                        }
                    }
                }
                _ if depth == 1 => {
                    if let Some(text) = before_arrow.as_mut() {
                        text.push(char);
                    }
                }
                _ => {}
            }
        }
    }
    keys
}

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap_or_else(|error| panic!("{}: {error}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            if path.file_name().is_some_and(|name| name != "target") {
                rust_files(&path, found);
            }
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn the_reader_finds_top_level_keys_only() {
    let keys = prop_keys(
        r#"
        inertia::render("x/Show", props! {
            // a comment, with => in it
            first => json!({ "inner" => 1, "name": 2 }),
            secondKey => list.iter().map(|item| { other => item }).collect::<Vec<_>>(),
            third => match kind { Kind::A => 1, _ => 2 },
        });
        let later = props! { fourth => 4 };
        let none = props! {};
        "#,
    );
    let expected: BTreeSet<String> = ["first", "secondKey", "third", "fourth"]
        .into_iter()
        .map(String::from)
        .collect();
    assert_eq!(keys, expected);
}

#[test]
fn the_shell_shares_the_props_the_navigation_needs() {
    let shared = prop_keys(&std::fs::read_to_string(Path::new(ROOT).join(SHARED_IN)).unwrap());
    for key in ["spaces", "navigation", "auth"] {
        assert!(
            shared.contains(key),
            "`{key}` is no longer read from {SHARED_IN}: {shared:?}"
        );
    }
}

#[test]
fn no_page_names_a_prop_the_shell_shares() {
    let shared_file = Path::new(ROOT).join(SHARED_IN);
    let shared = prop_keys(&std::fs::read_to_string(&shared_file).unwrap());
    let mut files = Vec::new();
    rust_files(&Path::new(ROOT).join("src"), &mut files);
    rust_files(&Path::new(ROOT).join("crates"), &mut files);
    assert!(files.len() > 100, "the walk found only {} source files", files.len());
    let mut pages = 0;
    let mut clashes = Vec::new();
    for file in files.iter().filter(|file| **file != shared_file) {
        let source = std::fs::read_to_string(file).unwrap();
        // The reader knows `props! { ... }` only; another bracket would be read as no props at all.
        for (at, _) in source.match_indices("props!") {
            let after = source[at + "props!".len()..].trim_start();
            assert!(
                after.starts_with('{') || !after.starts_with(['(', '[']),
                "{}: write `props! {{ ... }}` with braces, the check for shared names reads only those",
                file.display()
            );
        }
        let keys = prop_keys(&source);
        pages += usize::from(!keys.is_empty());
        for key in keys.intersection(&shared) {
            clashes.push(format!("{}: `{key}`", file.strip_prefix(ROOT).unwrap().display()));
        }
    }
    assert!(pages > 10, "only {pages} files with page props were read");
    assert!(
        clashes.is_empty(),
        "a page prop with the name of a shared prop replaces it for the whole shell on that page; rename the page's prop:\n{}",
        clashes.join("\n")
    );
}
