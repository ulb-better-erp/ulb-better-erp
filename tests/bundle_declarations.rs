//! A bundle slice edits no shared list (`okf/ops/bundles.md`, "Declared
//! ahead"). Found 2026-12-16: five parallel bundle lanes queued one after
//! another because each added a line to the root `Cargo.toml` (and so to
//! `Cargo.lock`), a block to `resources/js/i18n/de.ts` and a count to the
//! pinned demo rows of shared tables. Each such list is now declared ahead
//! or split into one file per bundle; these tests keep it that way for
//! every declared bundle, present and future.

use std::collections::BTreeSet;
use std::path::Path;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

fn read(path: &str) -> String {
    std::fs::read_to_string(Path::new(ROOT).join(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn names(dir: &str) -> BTreeSet<String> {
    std::fs::read_dir(Path::new(ROOT).join(dir))
        .unwrap_or_else(|error| panic!("{dir}: {error}"))
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// The declared bundles: one module per bundle in `src/bundles/`
/// (`board.rs` or `board/`), by bundle key (`sla-workflows`).
fn declared() -> BTreeSet<String> {
    names("src/bundles")
        .into_iter()
        .map(|name| name.strip_suffix(".rs").unwrap_or(&name).replace('_', "-"))
        .collect()
}

/// Bundle crates: directories of `crates/bundles/` with a manifest.
fn crates() -> BTreeSet<String> {
    names("crates/bundles")
        .into_iter()
        .filter(|name| {
            Path::new(ROOT)
                .join("crates/bundles")
                .join(name)
                .join("Cargo.toml")
                .is_file()
        })
        .collect()
}

#[test]
fn every_declared_bundle_has_its_crate_and_every_crate_is_declared() {
    let declared = declared();
    let crates = crates();
    assert!(
        declared.contains("tickets") && declared.len() > 20,
        "the walk sees src/bundles: {declared:?}"
    );
    let without_crate: Vec<&String> = declared.difference(&crates).collect();
    assert!(
        without_crate.is_empty(),
        "declared bundles without a crate; add a stub crate (comment-only src/lib.rs) in the declare pull request: {without_crate:?}"
    );
    let undeclared: Vec<&String> = crates.difference(&declared).collect();
    assert!(
        undeclared.is_empty(),
        "bundle crates without a module in src/bundles/: {undeclared:?}"
    );
}

/// The root manifest names every bundle crate, so a slice never adds the
/// line (and never changes `Cargo.lock` for it). A crate of zone V3 is an
/// optional dependency that the feature `zone-v3` enables (zone-deps).
#[test]
fn the_root_manifest_names_every_bundle_crate() {
    let manifest = read("Cargo.toml");
    let features = manifest
        .lines()
        .find(|line| line.starts_with("zone-v3 = "))
        .expect("feature zone-v3");
    let mut problems = Vec::new();
    for key in crates() {
        let line = manifest
            .lines()
            .find(|line| line.starts_with(&format!("ulb-bundle-{key} = ")));
        let v3 = read(&format!("crates/bundles/{key}/Cargo.toml")).contains("zone = \"v3\"");
        match line {
            None => problems.push(format!("{key}: no line `ulb-bundle-{key} = ...` in Cargo.toml")),
            Some(line) if !line.contains(&format!("path = \"crates/bundles/{key}\"")) => {
                problems.push(format!("{key}: `{line}` does not point at crates/bundles/{key}"));
            }
            Some(line) if v3 != line.contains("optional = true") => {
                problems.push(format!("{key}: zone V3 crates (and only they) are optional: `{line}`"));
            }
            Some(_) => {}
        }
        if v3 != features.contains(&format!("\"dep:ulb-bundle-{key}\"")) {
            problems.push(format!("{key}: zone-v3 enables exactly the V3 crates: `{features}`"));
        }
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

/// German texts: one file per top-level key in `resources/js/i18n/de/`;
/// `de.ts` only joins them and holds no text (its fixed form is checked
/// by `resources/js/i18n/index.test.ts`).
#[test]
fn the_text_table_holds_no_text_of_its_own() {
    let de = read("resources/js/i18n/de.ts");
    let quoted: Vec<&str> = de
        .lines()
        .filter(|line| !line.trim_start().starts_with("//") && !line.contains("import"))
        .filter(|line| line.contains('\'') && !line.contains("./de/"))
        .collect();
    assert!(
        quoted.is_empty(),
        "texts belong in resources/js/i18n/de/<key>.ts: {quoted:?}"
    );
    assert!(names("resources/js/i18n/de").len() > 20);
}

/// Demo rows are pinned per set: every file of `tests/fixtures/demo-rows/`
/// is named after a demo set, never after a table that several sets fill.
#[test]
fn demo_rows_are_pinned_per_set() {
    let sets: BTreeSet<&str> = app::registry::demo::ordered()
        .unwrap()
        .iter()
        .map(|set| set.key)
        .collect();
    let stray: Vec<String> = names("tests/fixtures/demo-rows")
        .into_iter()
        .filter(|name| !sets.contains(name.strip_suffix(".txt").unwrap_or(name)))
        .collect();
    assert!(stray.is_empty(), "demo-rows files that name no demo set: {stray:?}");
}
