//! Test selection per mutant for the nightly mutation run.
//!
//! cargo-mutants builds and runs every test program of the mutated package
//! for every mutant. Most mutants of the app crate are executed by one of its
//! ~75 test programs, yet each mutant relinked all of them (about 60 s) and
//! ran all of them (about 135 s). A test program that never executes the
//! mutated function cannot notice the mutation, so it may be left out
//! without changing the verdict.
//!
//! The test map records, from a coverage run of the unmutated tree, which
//! functions each test program executes. `cargo xtask mutant-cargo` stands in
//! for cargo (cargo-mutants reads `CARGO`): for `cargo test` it finds the
//! mutated line, the one marked line that differs from the checkout, and restricts the call to
//! the test programs that execute the enclosing function. Everything it does
//! not understand runs unchanged. What coverage cannot see (code evaluated at
//! compile time, doc tests) is left to the weekly full run without
//! selection (`okf/ops/ci.md`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::Value;

/// The comment cargo-mutants puts on the line it changed.
pub const MARKER: &str = "~ changed by cargo-mutants ~";

/// One test program of a package, as cargo selects it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Target {
    /// The unit tests of the library: `--lib`.
    Lib,
    /// The unit tests of a binary: `--bin <name>`.
    Bin(String),
    /// An integration test program: `--test <name>`.
    Test(String),
}

impl Target {
    /// The target from cargo's `kind` and `name`; other kinds (examples,
    /// benches) are not test programs of a plain `cargo test`.
    #[must_use]
    pub fn from_kind(kind: &str, name: &str) -> Option<Self> {
        match kind {
            "lib" | "rlib" | "dylib" | "cdylib" | "staticlib" | "proc-macro" => Some(Self::Lib),
            "bin" => Some(Self::Bin(name.to_owned())),
            "test" => Some(Self::Test(name.to_owned())),
            _ => None,
        }
    }

    /// `kind` and `name` columns of the map.
    fn columns(&self) -> (&str, &str) {
        match self {
            Self::Lib => ("lib", "-"),
            Self::Bin(name) => ("bin", name),
            Self::Test(name) => ("test", name),
        }
    }

    /// The arguments of `cargo test` that select this program.
    #[must_use]
    pub fn args(&self) -> Vec<String> {
        match self {
            Self::Lib => vec!["--lib".to_owned()],
            Self::Bin(name) => vec!["--bin".to_owned(), name.clone()],
            Self::Test(name) => vec!["--test".to_owned(), name.clone()],
        }
    }
}

/// What the coverage run saw of one test program.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Program {
    /// The program did not pass, or left no profile: its coverage may be
    /// incomplete, so it runs for every mutant of its package.
    pub always: bool,
    /// Line ranges (first, last) of the functions it executed, per file
    /// relative to the workspace root.
    pub functions: BTreeMap<String, Vec<(u32, u32)>>,
}

/// What one coverage run saw.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct TestMap {
    /// Test programs per package (cargo package name).
    pub packages: BTreeMap<String, BTreeMap<Target, Program>>,
    /// Line ranges of every function coverage instruments, executed or
    /// not, per file. A line outside all of them (a constant evaluated at
    /// compile time, a body a macro hides from coverage, a file coverage
    /// names differently) gives no evidence: its mutant runs every program.
    pub known: BTreeMap<String, Vec<(u32, u32)>>,
}

impl TestMap {
    /// Whether the map has no package.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.packages.is_empty()
    }
}

/// Whether one of `ranges` contains `line`.
pub(super) fn contains(ranges: &[(u32, u32)], line: u32) -> bool {
    ranges.iter().any(|(first, last)| (*first..=*last).contains(&line))
}

/// A workspace path without `.` and `..` steps: `src/../database/x.rs` is
/// `database/x.rs`, as the file is found on disk.
#[must_use]
pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    parts.join("/")
}

/// Reads a map written by [`write_map`].
///
/// # Errors
///
/// A line that is not `code`, `target` or `fn` with its columns.
pub fn parse_map(text: &str) -> Result<TestMap, String> {
    let mut map = TestMap::default();
    for (number, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        let bad = || format!("test map line {}: {line:?}", number + 1);
        if let ["code", file, first, last] = columns.as_slice() {
            let range = (first.parse().map_err(|_| bad())?, last.parse().map_err(|_| bad())?);
            map.known.entry((*file).to_owned()).or_default().push(range);
            continue;
        }
        let target = match columns.get(2..4) {
            Some([kind, name]) => Target::from_kind(kind, name).ok_or_else(bad)?,
            _ => return Err(bad()),
        };
        let program = map
            .packages
            .entry(columns[1].to_owned())
            .or_default()
            .entry(target)
            .or_default();
        match columns.as_slice() {
            ["target", _, _, _, state] => program.always |= *state != "ok",
            ["fn", _, _, _, file, first, last] => {
                let first = first.parse().map_err(|_| bad())?;
                let last = last.parse().map_err(|_| bad())?;
                program
                    .functions
                    .entry((*file).to_owned())
                    .or_default()
                    .push((first, last));
            }
            _ => return Err(bad()),
        }
    }
    Ok(map)
}

/// The map as text: one `target` line per program, one `fn` line per
/// executed function, one `code` line per known function.
#[must_use]
pub fn write_map(map: &TestMap) -> String {
    let mut text = String::from("# Test map of the mutation run (cargo xtask test-map); okf/ops/ci.md.\n");
    for (file, ranges) in &map.known {
        for (first, last) in ranges {
            let _ = writeln!(text, "code\t{file}\t{first}\t{last}");
        }
    }
    for (package, programs) in &map.packages {
        for (target, program) in programs {
            let (kind, name) = target.columns();
            let state = if program.always { "always" } else { "ok" };
            let _ = writeln!(text, "target\t{package}\t{kind}\t{name}\t{state}");
            for (file, ranges) in &program.functions {
                for (first, last) in ranges {
                    let _ = writeln!(text, "fn\t{package}\t{kind}\t{name}\t{file}\t{first}\t{last}");
                }
            }
        }
    }
    text
}

/// The package a `cargo test` call of cargo-mutants tests:
/// `--package=<name>@<version>`, `--package <name>` or `-p <name>`.
#[must_use]
pub fn package_of(args: &[String]) -> Option<String> {
    let mut packages = Vec::new();
    for (at, arg) in args.iter().enumerate() {
        if arg == "--" {
            break;
        }
        let spec = if let Some(spec) = arg.strip_prefix("--package=") {
            Some(spec.to_owned())
        } else if arg == "--package" || arg == "-p" {
            args.get(at + 1).cloned()
        } else {
            None
        };
        if let Some(spec) = spec {
            packages.push(spec.split('@').next().unwrap_or_default().to_owned());
        }
    }
    // Several packages (or none) are not one mutant's package: no selection.
    match packages.as_slice() {
        [one] if !one.is_empty() => Some(one.clone()),
        _ => None,
    }
}

/// The test programs of `package` that a mutant on `line` of `file` needs,
/// or `None` to run all of them.
///
/// A program is needed when it executed a function whose lines contain the
/// mutated line, or when its coverage is incomplete (`always`). A line that
/// no function coverage knows contains gives no evidence: all programs run.
/// A known line no program executes cannot be caught; the library's unit
/// tests stand in for the run, and a package without a library runs
/// everything.
#[must_use]
pub fn select(map: &TestMap, package: &str, file: &str, line: u32) -> Option<Vec<Target>> {
    let programs = map.packages.get(package)?;
    if !map.known.get(file).is_some_and(|ranges| contains(ranges, line)) {
        return None;
    }
    let needed: Vec<Target> = programs
        .iter()
        .filter(|(_, program)| {
            program.always || program.functions.get(file).is_some_and(|ranges| contains(ranges, line))
        })
        .map(|(target, _)| target.clone())
        .collect();
    if !needed.is_empty() {
        return Some(needed);
    }
    programs.contains_key(&Target::Lib).then(|| vec![Target::Lib])
}

/// The arguments for the real cargo: a `cargo test` call of one package with
/// a mutated line gets its selection right after `test`; every other call
/// stays as it is.
#[must_use]
pub fn rewrite(args: &[String], map: &TestMap, mutated: Option<(&str, u32)>) -> Vec<String> {
    let selection = (args.first().map(String::as_str) == Some("test"))
        .then(|| package_of(args))
        .flatten()
        .zip(mutated)
        .and_then(|(package, (file, line))| select(map, &package, file, line));
    match selection {
        Some(targets) => {
            let mut rewritten = vec![args[0].clone()];
            rewritten.extend(targets.iter().flat_map(Target::args));
            rewritten.extend_from_slice(&args[1..]);
            rewritten
        }
        None => args.to_vec(),
    }
}

/// The mutated file (relative to `copy`, with `/`) and its first changed
/// line: the one `.rs` file that carries [`MARKER`] and differs from the
/// same file under `source`, the unmutated tree. A file that only mentions
/// the marker (this module does) is the same in both trees and does not
/// count. `None` without a mutation, or when more than one file differs:
/// then every program runs. Build output, dependencies and hidden
/// directories are skipped.
#[must_use]
pub fn find_mutation(copy: &Path, source: &Path) -> Option<(String, u32)> {
    let mut found = Vec::new();
    let mut stack = vec![copy.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !(name.starts_with('.') || name == "target" || name == "node_modules") {
                    stack.push(path);
                }
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&path) else { continue };
            if !text.contains(MARKER) {
                continue;
            }
            let Ok(relative) = path.strip_prefix(copy) else {
                continue;
            };
            let original = fs::read_to_string(source.join(relative)).unwrap_or_default();
            let changed = text
                .lines()
                .zip(original.lines().chain(std::iter::repeat("")))
                .position(|(a, b)| a != b);
            if let Some(index) = changed {
                let parts: Vec<String> = relative
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy().into_owned())
                    .collect();
                found.push((parts.join("/"), u32::try_from(index + 1).ok()?));
            }
        }
    }
    match found.as_slice() {
        [one] => Some(one.clone()),
        _ => None,
    }
}

/// One test program built by `cargo test --no-run --message-format=json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Built {
    /// Cargo package name.
    pub package: String,
    /// The program.
    pub target: Target,
    /// Path of the executable.
    pub executable: String,
}

/// The package name of a cargo package id: `path+file:///x/loadtest#ulb-load@0.0.0`
/// names it after `#`, `path+file:///x/xtask#0.0.0` only by its directory.
#[must_use]
pub fn package_name(id: &str) -> Option<String> {
    let (url, fragment) = id.rsplit_once('#')?;
    match fragment.split_once('@') {
        Some((name, _)) => Some(name.to_owned()),
        None => url
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .map(str::to_owned),
    }
}

/// The test programs in cargo's JSON messages (one object per line).
#[must_use]
pub fn built_programs(messages: &str) -> Vec<Built> {
    messages
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact" && message["profile"]["test"] == true)
        .filter_map(|message| {
            let executable = message["executable"].as_str()?.to_owned();
            let package = package_name(message["package_id"].as_str()?)?;
            let kind = message["target"]["kind"][0].as_str()?;
            let target = Target::from_kind(kind, message["target"]["name"].as_str()?)?;
            Some(Built {
                package,
                target,
                executable,
            })
        })
        .collect()
}

/// The map from the built programs and what each left in the coverage run:
/// `None` when it left no profile, else whether it passed and its function
/// lines `file\tfirst\tlast\texecuted` (absolute paths, `executed` 1 or 0;
/// files outside `root` are dependencies and dropped, paths normalized).
#[must_use]
pub fn build_map(programs: &[(Built, Option<(bool, String)>)], root: &str) -> TestMap {
    let prefix = format!("{}/", root.trim_end_matches('/'));
    let mut map = TestMap::default();
    for (built, seen) in programs {
        let program = map
            .packages
            .entry(built.package.clone())
            .or_default()
            .entry(built.target.clone())
            .or_default();
        let Some((passed, functions)) = seen else {
            program.always = true;
            continue;
        };
        program.always |= !passed;
        for line in functions.lines() {
            let columns: Vec<&str> = line.split('\t').collect();
            let [file, first, last, executed] = columns.as_slice() else {
                continue;
            };
            let (Some(file), Ok(first), Ok(last)) = (file.strip_prefix(&prefix), first.parse(), last.parse()) else {
                continue;
            };
            let file = normalize(file);
            let known = map.known.entry(file.clone()).or_default();
            if !known.contains(&(first, last)) {
                known.push((first, last));
            }
            if *executed == "1" {
                let ranges = program.functions.entry(file).or_default();
                if !ranges.contains(&(first, last)) {
                    ranges.push((first, last));
                }
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_owned).collect()
    }

    fn sample() -> TestMap {
        parse_map(
            "# comment\n\
             code\tsrc/a.rs\t1\t40\n\
             code\tsrc/b.rs\t1\t5\n\
             code\tsrc/main.rs\t1\t20\n\
             target\tapp\tlib\t-\tok\n\
             fn\tapp\tlib\t-\tsrc/a.rs\t10\t20\n\
             target\tapp\ttest\tregistry\tok\n\
             fn\tapp\ttest\tregistry\tsrc/a.rs\t15\t30\n\
             fn\tapp\ttest\tregistry\tsrc/b.rs\t1\t5\n\
             target\tapp\ttest\tflaky\talways\n\
             target\ttool\tbin\ttool\tok\n\
             fn\ttool\tbin\ttool\tsrc/main.rs\t3\t9\n",
        )
        .expect("valid map")
    }

    #[test]
    fn parse_map_reads_targets_functions_and_always() {
        let map = sample();
        let app = &map.packages["app"];
        assert_eq!(app.len(), 3);
        assert!(app[&Target::Test("flaky".into())].always);
        assert!(!app[&Target::Lib].always);
        assert_eq!(
            app[&Target::Test("registry".into())].functions["src/a.rs"],
            vec![(15, 30)]
        );
        assert_eq!(
            map.packages["tool"][&Target::Bin("tool".into())].functions["src/main.rs"],
            vec![(3, 9)]
        );
    }

    #[test]
    fn parse_map_refuses_broken_lines() {
        for line in [
            "target\tapp\tlib\t-",
            "fn\tapp\tlib\t-\tsrc/a.rs\tx\t2",
            "fn\tapp\tlib\t-\tsrc/a.rs\t1\ty",
            "other\tapp\tlib\t-\tok",
            "code\tsrc/a.rs\tx\t2",
            "code\tsrc/a.rs\t1",
            "target\tapp\texample\tx\tok",
            "target",
        ] {
            assert!(parse_map(line).is_err(), "{line}");
        }
    }

    #[test]
    fn write_map_and_parse_map_agree() {
        let map = sample();
        assert_eq!(parse_map(&write_map(&map)).expect("written map parses"), map);
        assert!(write_map(&map).contains("target\tapp\ttest\tflaky\talways\n"));
        assert!(write_map(&map).contains("fn\ttool\tbin\ttool\tsrc/main.rs\t3\t9\n"));
        assert!(write_map(&map).contains("code\tsrc/a.rs\t1\t40\n"));
    }

    #[test]
    fn package_of_reads_every_spelling_and_refuses_several() {
        assert_eq!(
            package_of(&args("test --no-run --package=app@0.1.0")),
            Some("app".into())
        );
        assert_eq!(package_of(&args("test --package app")), Some("app".into()));
        assert_eq!(package_of(&args("test -p app --verbose")), Some("app".into()));
        assert_eq!(package_of(&args("test -p app -p tool")), None);
        assert_eq!(package_of(&args("test --workspace")), None);
        assert_eq!(package_of(&args("test -- --package=app")), None);
        assert_eq!(package_of(&args("test --package=")), None);
        assert_eq!(package_of(&args("test -p")), None);
    }

    #[test]
    fn select_takes_the_programs_that_execute_the_line_and_the_incomplete_ones() {
        let map = sample();
        let flaky = Target::Test("flaky".into());
        let registry = Target::Test("registry".into());
        assert_eq!(
            select(&map, "app", "src/a.rs", 12),
            Some(vec![Target::Lib, flaky.clone()])
        );
        assert_eq!(
            select(&map, "app", "src/a.rs", 15),
            Some(vec![Target::Lib, flaky.clone(), registry.clone()])
        );
        assert_eq!(
            select(&map, "app", "src/a.rs", 20),
            Some(vec![Target::Lib, flaky.clone(), registry.clone()])
        );
        assert_eq!(select(&map, "app", "src/a.rs", 21), Some(vec![flaky.clone(), registry]));
        assert_eq!(select(&map, "app", "src/a.rs", 31), Some(vec![flaky]));
        assert_eq!(select(&map, "unknown", "src/a.rs", 12), None);
    }

    #[test]
    fn select_falls_back_to_the_library_or_to_everything() {
        let map = parse_map(
            "code\tsrc/a.rs\t1\t1\ncode\tsrc/main.rs\t1\t1\n\
             target\tapp\tlib\t-\tok\ntarget\tapp\ttest\tx\tok\ntarget\ttool\tbin\ttool\tok\n",
        )
        .expect("valid map");
        assert_eq!(select(&map, "app", "src/a.rs", 1), Some(vec![Target::Lib]));
        assert_eq!(select(&map, "tool", "src/main.rs", 1), None);
    }

    /// The guarantee of the selection, for every line of every file of a
    /// generated map: each program that executed a function around the line
    /// is selected. A selection that dropped one could report a caught
    /// mutant as missed.
    #[test]
    fn select_never_drops_a_program_that_executes_the_mutated_line() {
        let mut map = TestMap::default();
        let mut seed: u32 = 7;
        let mut next = |limit: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % limit
        };
        for program in 0..12 {
            let target = if program == 0 {
                Target::Lib
            } else {
                Target::Test(format!("t{program}"))
            };
            let entry = map
                .packages
                .entry("app".to_owned())
                .or_default()
                .entry(target)
                .or_default();
            for _ in 0..next(6) {
                let file = format!("src/f{}.rs", next(4));
                let first = 1 + next(60);
                let range = (first, first + next(15));
                entry.functions.entry(file.clone()).or_default().push(range);
                map.known.entry(file).or_default().push(range);
            }
            // Functions no program executed are known too.
            let first = 1 + next(60);
            map.known
                .entry(format!("src/f{}.rs", next(4)))
                .or_default()
                .push((first, first + next(15)));
        }
        for file in (0..4).map(|n| format!("src/f{n}.rs")) {
            for line in 1..80 {
                // `None` runs every program, which drops none.
                let Some(selected) = select(&map, "app", &file, line) else {
                    continue;
                };
                for (target, program) in &map.packages["app"] {
                    let executes = program
                        .functions
                        .get(&file)
                        .is_some_and(|ranges| ranges.iter().any(|(a, b)| *a <= line && line <= *b));
                    if executes {
                        assert!(selected.contains(target), "{file}:{line} drops {target:?}");
                    }
                }
            }
        }
    }

    /// The release run of 2026-12-15 found mutants that no test ran: a
    /// constant (`16 * 1024`, evaluated at compile time), the body of a
    /// `#[seeder]` function (the macro hides it from coverage) and a module
    /// under `#[path = "../database/..."]`. None of their lines is in a
    /// function coverage knows, so each runs every program.
    #[test]
    fn a_line_coverage_does_not_know_runs_every_program() {
        let map = sample();
        assert_eq!(select(&map, "app", "src/a.rs", 41), None, "after every known function");
        assert_eq!(select(&map, "app", "src/b.rs", 6), None);
        assert_eq!(
            select(&map, "app", "src/unknown.rs", 1),
            None,
            "a file coverage never named"
        );
        assert_eq!(
            select(&map, "app", "src/b.rs", 5),
            Some(vec![Target::Test("flaky".into()), Target::Test("registry".into())])
        );
    }

    #[test]
    fn normalize_resolves_dot_steps() {
        assert_eq!(normalize("src/../database/seeders/mod.rs"), "database/seeders/mod.rs");
        assert_eq!(normalize("./src//a/./b.rs"), "src/a/b.rs");
        assert_eq!(normalize("a/b/../../c.rs"), "c.rs");
        assert_eq!(normalize("src/a.rs"), "src/a.rs");
    }

    #[test]
    fn rewrite_selects_only_for_a_test_call_of_one_package_with_a_mutant() {
        let map = sample();
        assert_eq!(
            rewrite(&args("test --no-run --package=app@0.1.0"), &map, Some(("src/a.rs", 25))),
            args("test --test flaky --test registry --no-run --package=app@0.1.0")
        );
        assert_eq!(
            rewrite(
                &args("test --package=tool@0.1.0 -- --x"),
                &map,
                Some(("src/main.rs", 3))
            ),
            args("test --bin tool --package=tool@0.1.0 -- --x")
        );
        for unchanged in [
            (args("test --package=app@0.1.0"), None),
            (args("build --package=app@0.1.0"), Some(("src/a.rs", 25))),
            (args("test --workspace"), Some(("src/a.rs", 25))),
            (args("test --package=other@1.0.0"), Some(("src/a.rs", 25))),
            (Vec::new(), Some(("src/a.rs", 25))),
        ] {
            assert_eq!(rewrite(&unchanged.0, &map, unchanged.1), unchanged.0);
        }
    }

    #[test]
    fn target_args_and_kinds() {
        assert_eq!(Target::Lib.args(), args("--lib"));
        assert_eq!(Target::Bin("x".into()).args(), args("--bin x"));
        assert_eq!(Target::Test("y".into()).args(), args("--test y"));
        for kind in ["lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"] {
            assert_eq!(Target::from_kind(kind, "n"), Some(Target::Lib));
        }
        assert_eq!(Target::from_kind("example", "n"), None);
        assert_eq!(Target::from_kind("bench", "n"), None);
    }

    /// Two trees in a fresh temporary folder: `copy` (as cargo-mutants
    /// builds it) and `source` (the checkout).
    fn trees(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let root = std::env::temp_dir().join(format!("xtask-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (copy, source) = (root.join("copy"), root.join("source"));
        for tree in [&copy, &source] {
            for dir in ["src/deep", "crates/x/src", "target/debug", "node_modules/x", ".git"] {
                fs::create_dir_all(tree.join(dir)).expect("dir");
            }
        }
        (copy, source)
    }

    /// Writes `text` to `path` in both trees.
    fn both(copy: &Path, source: &Path, path: &str, text: &str) {
        fs::write(copy.join(path), text).expect("write");
        fs::write(source.join(path), text).expect("write");
    }

    #[test]
    fn find_mutation_finds_the_changed_line_and_skips_build_output() {
        let (copy, source) = trees("mutation");
        let marked = format!("fn x() {{}}\n/* {MARKER} */\n");
        for skipped in [
            "target/debug/a.rs",
            "node_modules/x/a.rs",
            ".git/a.rs",
            "src/deep/notes.txt",
        ] {
            fs::write(copy.join(skipped), &marked).expect("write");
        }
        both(&copy, &source, "src/plain.rs", "fn y() {}\n");
        assert_eq!(find_mutation(&copy, &source), None);
        both(&copy, &source, "src/deep/m.rs", "a\nb\n    x()\n}\n");
        fs::write(
            copy.join("src/deep/m.rs"),
            format!("a\nb\n    true /* {MARKER} */\n}}\n"),
        )
        .expect("write");
        assert_eq!(find_mutation(&copy, &source), Some(("src/deep/m.rs".to_owned(), 3)));
        assert_eq!(find_mutation(&copy.join("missing"), &source), None);
        fs::remove_dir_all(copy.parent().expect("root")).expect("clean up");
    }

    /// The selection of the first release run found this module, which
    /// names the marker in its source, before the mutated file, and ran 63
    /// files' mutants against no test at all. Any file that mentions the
    /// marker without being mutated, wherever the walk meets it, is skipped;
    /// two mutated files mean no selection.
    #[test]
    fn find_mutation_ignores_files_that_only_mention_the_marker() {
        let (copy, source) = trees("mention");
        let mention = format!("pub const MARKER: &str = \"{MARKER}\";\n");
        for path in ["crates/x/src/select.rs", "src/a.rs", "src/deep/z.rs"] {
            both(&copy, &source, path, &mention);
        }
        both(&copy, &source, "src/deep/m.rs", "fn f() -> bool {\n    g()\n}\n");
        fs::write(
            copy.join("src/deep/m.rs"),
            format!("fn f() -> bool {{\n    true /* {MARKER} */\n}}\n"),
        )
        .expect("write");
        assert_eq!(find_mutation(&copy, &source), Some(("src/deep/m.rs".to_owned(), 2)));
        fs::write(copy.join("src/a.rs"), format!("{mention}/* {MARKER} */\n")).expect("write");
        assert_eq!(find_mutation(&copy, &source), None, "two changed files");
        fs::remove_dir_all(copy.parent().expect("root")).expect("clean up");
    }

    #[test]
    fn package_name_reads_both_id_forms() {
        assert_eq!(
            package_name("path+file:///w/crates/loadtest#ulb-load@0.0.0"),
            Some("ulb-load".into())
        );
        assert_eq!(package_name("path+file:///w/crates/xtask#0.0.0"), Some("xtask".into()));
        assert_eq!(package_name("path+file:///#0.0.0"), None);
        assert_eq!(package_name("no fragment"), None);
    }

    #[test]
    fn built_programs_reads_the_test_executables_only() {
        let messages = [
            r#"{"reason":"compiler-artifact","package_id":"path+file:///w#ulb-better-erp@0.1.0","target":{"kind":["lib"],"name":"app"},"profile":{"test":true},"executable":"/w/target/debug/deps/app-1"}"#,
            r#"{"reason":"compiler-artifact","package_id":"path+file:///w/crates/xtask#0.0.0","target":{"kind":["test"],"name":"workflows"},"profile":{"test":true},"executable":"/w/target/debug/deps/workflows-2"}"#,
            r#"{"reason":"compiler-artifact","package_id":"path+file:///w#ulb-better-erp@0.1.0","target":{"kind":["lib"],"name":"app"},"profile":{"test":false},"executable":null}"#,
            r#"{"reason":"compiler-artifact","package_id":"path+file:///w#ulb-better-erp@0.1.0","target":{"kind":["example"],"name":"e"},"profile":{"test":true},"executable":"/w/e"}"#,
            r#"{"reason":"build-finished","success":true}"#,
            "not json",
        ]
        .join("\n");
        assert_eq!(
            built_programs(&messages),
            vec![
                Built {
                    package: "ulb-better-erp".into(),
                    target: Target::Lib,
                    executable: "/w/target/debug/deps/app-1".into()
                },
                Built {
                    package: "xtask".into(),
                    target: Target::Test("workflows".into()),
                    executable: "/w/target/debug/deps/workflows-2".into()
                },
            ]
        );
    }

    #[test]
    fn build_map_keeps_workspace_files_and_marks_incomplete_programs() {
        let built = |name: &str| Built {
            package: "app".into(),
            target: Target::Test(name.into()),
            executable: format!("/w/target/{name}"),
        };
        let functions = "/w/src/a.rs\t3\t9\t1\n/w/src/a.rs\t3\t9\t1\n/w/src/a.rs\t12\t20\t0\n\
                         /w/src/../database/s.rs\t1\t4\t1\n/home/.cargo/registry/x.rs\t1\t2\t1\n\
                         broken\n/w/src/b.rs\tx\t2\t1\n/w/src/b.rs\t1\t2\n";
        let map = build_map(
            &[
                (built("passed"), Some((true, functions.to_owned()))),
                (built("failed"), Some((false, "/w/src/c.rs\t1\t1\t1\n".to_owned()))),
                (built("silent"), None),
            ],
            "/w/",
        );
        let app = &map.packages["app"];
        let passed = &app[&Target::Test("passed".into())];
        assert!(!passed.always);
        assert_eq!(passed.functions.len(), 2);
        assert_eq!(passed.functions["src/a.rs"], vec![(3, 9)]);
        assert_eq!(passed.functions["database/s.rs"], vec![(1, 4)]);
        assert_eq!(
            map.known["src/a.rs"],
            vec![(3, 9), (12, 20)],
            "unexecuted functions are known"
        );
        assert_eq!(map.known.len(), 3);
        assert!(app[&Target::Test("failed".into())].always);
        assert_eq!(app[&Target::Test("failed".into())].functions["src/c.rs"], vec![(1, 1)]);
        assert!(app[&Target::Test("silent".into())].always);
    }
}
