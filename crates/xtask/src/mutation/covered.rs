//! Whether the test selection gives every mutant a test, checked against the
//! list of mutants when the test map is made (`cargo xtask test-map`, #758).
//!
//! cargo-mutants prints a missed mutant of a small crate as "0s test": its
//! unit tests take milliseconds. That reads like a mutant no test ran for,
//! and only the map can tell the two apart.

use serde_json::Value;

use super::select::{Program, TestMap, contains, normalize, select};

/// One mutant of `cargo mutants --list --json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mutant {
    /// `file:line:column: what changes`.
    pub name: String,
    pub package: String,
    /// Relative to the workspace root, without `..` steps, as in the map.
    pub file: String,
    /// The first line it changes.
    pub line: u32,
}

/// The mutants in the output of `cargo mutants --list --json`.
///
/// # Errors
///
/// No JSON list, or an entry without name, package, file or line.
pub fn listed(json: &str) -> Result<Vec<Mutant>, String> {
    let entries: Vec<Value> = serde_json::from_str(json).map_err(|error| format!("mutant list: {error}"))?;
    entries
        .iter()
        .map(|entry| {
            let text = |key: &str| entry[key].as_str().map(str::to_owned);
            let line = entry["span"]["start"]["line"]
                .as_u64()
                .and_then(|line| u32::try_from(line).ok());
            match (text("name"), text("package"), text("file"), line) {
                (Some(name), Some(package), Some(file), Some(line)) => Ok(Mutant {
                    name,
                    package,
                    file: normalize(&file),
                    line,
                }),
                _ => Err(format!("mutant list: no name, package, file or line in {entry}")),
            }
        })
        .collect()
}

/// What the selection does for a list of mutants.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Covered {
    /// Mutants whose selection holds a program that executes their function,
    /// or one whose coverage is incomplete.
    pub reached: usize,
    /// Mutants on a line no function coverage knows contains: every program
    /// of their package runs.
    pub unknown: usize,
    /// Mutants in a function no test program executes: nothing can catch them.
    pub unexecuted: Vec<String>,
    /// Mutants in a function some program executes while the selection holds
    /// none that does: the selection lost it, or only the tests of another
    /// package run the function, and cargo-mutants never starts those.
    pub unreached: Vec<String>,
}

/// Sorts `mutants` by what the selection of `map` runs for them.
#[must_use]
pub fn covered(map: &TestMap, mutants: &[Mutant]) -> Covered {
    let mut covered = Covered::default();
    for mutant in mutants {
        let executes = |program: &Program| {
            program
                .functions
                .get(&mutant.file)
                .is_some_and(|ranges| contains(ranges, mutant.line))
        };
        let selected = select(map, &mutant.package, &mutant.file, mutant.line);
        let reached = map.packages.get(&mutant.package).is_some_and(|programs| {
            programs
                .iter()
                .filter(|(target, _)| selected.as_ref().is_none_or(|selected| selected.contains(target)))
                .any(|(_, program)| program.always || executes(program))
        });
        if !map
            .known
            .get(&mutant.file)
            .is_some_and(|ranges| contains(ranges, mutant.line))
        {
            covered.unknown += 1;
        } else if reached {
            covered.reached += 1;
        } else if map
            .packages
            .values()
            .flat_map(|programs| programs.values())
            .any(executes)
        {
            covered.unreached.push(mutant.name.clone());
        } else {
            covered.unexecuted.push(mutant.name.clone());
        }
    }
    covered
}

/// The result as text for the log of the job.
#[must_use]
pub fn report(covered: &Covered) -> String {
    let mut text = format!(
        "{} mutants run a test program that executes their function, {} lie outside every function \
         coverage knows and run all programs, {} lie in a function no test executes:\n",
        covered.reached,
        covered.unknown,
        covered.unexecuted.len()
    );
    for name in &covered.unexecuted {
        text.push_str("no test executes: ");
        text.push_str(name);
        text.push('\n');
    }
    text
}

/// What makes the map unfit for selecting: a mutant that a test could catch
/// gets none, or no test program left a complete coverage (every mutant would
/// then run its whole package, and the shards their timeout).
#[must_use]
pub fn problems(map: &TestMap, covered: &Covered) -> Vec<String> {
    let mut problems: Vec<String> = covered
        .unreached
        .iter()
        .map(|name| format!("{name}: tests execute this function, but none of its own package; add a unit test there"))
        .collect();
    if map
        .packages
        .values()
        .flat_map(|programs| programs.values())
        .all(|program| program.always)
    {
        problems.push(
            "no test program passed and left a coverage profile: was it built without instrumentation?".to_owned(),
        );
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::super::select::parse_map;
    use super::*;

    const MAP: &str = "code\tsrc/a.rs\t1\t40\n\
        code\tcrates/b/src/lib.rs\t1\t30\n\
        target\tapp\tlib\t-\tok\n\
        fn\tapp\tlib\t-\tsrc/a.rs\t1\t10\n\
        target\tapp\ttest\tpages\tok\n\
        fn\tapp\ttest\tpages\tsrc/a.rs\t11\t20\n\
        fn\tapp\ttest\tpages\tcrates/b/src/lib.rs\t11\t20\n\
        target\tb\tlib\t-\tok\n\
        fn\tb\tlib\t-\tcrates/b/src/lib.rs\t1\t10\n";

    fn mutant(package: &str, file: &str, line: u32) -> Mutant {
        Mutant {
            name: format!("{file}:{line}"),
            package: package.to_owned(),
            file: file.to_owned(),
            line,
        }
    }

    fn map(text: &str) -> TestMap {
        parse_map(text).expect("valid map")
    }

    /// Every line of both files: the function a test of the own package
    /// executes, one only another package's test executes, one nobody
    /// executes, and lines outside every function.
    #[test]
    fn every_mutant_line_is_sorted_by_the_test_it_gets() {
        let lib: Vec<Mutant> = (1..=33).map(|line| mutant("b", "crates/b/src/lib.rs", line)).collect();
        let found = covered(&map(MAP), &lib);
        assert_eq!((found.reached, found.unknown), (10, 3));
        let names = |lines: std::ops::RangeInclusive<u32>| -> Vec<String> {
            lines.map(|line| format!("crates/b/src/lib.rs:{line}")).collect()
        };
        assert_eq!(found.unreached, names(11..=20));
        assert_eq!(found.unexecuted, names(21..=30));

        let app: Vec<Mutant> = (1..=41).map(|line| mutant("app", "src/a.rs", line)).collect();
        let found = covered(&map(MAP), &app);
        assert_eq!((found.reached, found.unknown, found.unexecuted.len()), (20, 1, 20));
        assert_eq!(found.unreached, Vec::<String>::new());
    }

    #[test]
    fn a_program_with_incomplete_coverage_reaches_its_whole_package() {
        let map = map(&MAP.replace("target\tb\tlib\t-\tok", "target\tb\tlib\t-\talways"));
        let found = covered(&map, &[mutant("b", "crates/b/src/lib.rs", 15)]);
        assert_eq!((found.reached, found.unreached.len()), (1, 0));
        assert_eq!(
            problems(&map, &found),
            Vec::<String>::new(),
            "other programs are complete"
        );
    }

    #[test]
    fn a_mutant_without_its_test_and_a_map_without_coverage_are_problems() {
        let complete = map(MAP);
        let found = covered(&complete, &[mutant("b", "crates/b/src/lib.rs", 15)]);
        let named = problems(&complete, &found);
        assert_eq!(named.len(), 1);
        assert!(named[0].starts_with("crates/b/src/lib.rs:15: "), "{named:?}");
        let fine = covered(&complete, &[mutant("b", "crates/b/src/lib.rs", 5)]);
        assert_eq!(problems(&complete, &fine), Vec::<String>::new());

        let blind = map("target\tapp\tlib\t-\talways\ntarget\tb\tlib\t-\talways\n");
        assert_eq!(problems(&blind, &Covered::default()).len(), 1);
        assert_eq!(
            problems(&TestMap::default(), &Covered::default()).len(),
            1,
            "an empty map"
        );
    }

    #[test]
    fn the_report_counts_and_names_what_no_test_executes() {
        let found = Covered {
            reached: 7,
            unknown: 2,
            unexecuted: vec!["src/a.rs:21:5: replace f with ()".to_owned()],
            unreached: Vec::new(),
        };
        let text = report(&found);
        assert!(text.starts_with("7 mutants run a test program"), "{text}");
        assert!(
            text.contains(", 2 lie outside") && text.contains(", 1 lie in"),
            "{text}"
        );
        assert!(
            text.ends_with("\nno test executes: src/a.rs:21:5: replace f with ()\n"),
            "{text}"
        );
    }

    #[test]
    fn listed_reads_the_json_list_and_refuses_an_incomplete_entry() {
        let entry = r#"{"name":"src/a.rs:4:9: replace > with >= in f","package":"app","file":"src/a.rs",
            "span":{"start":{"line":4,"column":9},"end":{"line":4,"column":10}}}"#;
        assert_eq!(
            listed(&format!("[{entry}]")),
            Ok(vec![Mutant {
                name: "src/a.rs:4:9: replace > with >= in f".to_owned(),
                package: "app".to_owned(),
                file: "src/a.rs".to_owned(),
                line: 4
            }])
        );
        // cargo-mutants keeps the steps of `#[path = "../database/x.rs"]`.
        let stepped = entry.replace(r#""file":"src/a.rs""#, r#""file":"src/../database/x.rs""#);
        let read = listed(&format!("[{stepped}]")).expect("a list");
        assert_eq!(read[0].file, "database/x.rs");
        for key in ["name", "package", "file", "line"] {
            let broken = entry.replacen(&format!("\"{key}\""), "\"other\"", 1);
            assert!(listed(&format!("[{broken}]")).is_err(), "{key}");
        }
        assert!(listed("src/a.rs:4:9: text").is_err());
    }
}
