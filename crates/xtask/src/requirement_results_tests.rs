use super::*;
use crate::requirement_tests::ledger;

fn rows(rows: &[&str]) -> Vec<Row> {
    ledger(&[(
        "okf/requirements/acceptance.md".to_owned(),
        format!(
            "---\ntype: Requirements Acceptance\n---\n\n| ID | Criterion | Release 1 |\n|---|---|---|\n{}\n",
            rows.join("\n")
        ),
    )])
}

fn runs(entries: &[(&str, usize, &[&str])]) -> BTreeMap<String, Runs> {
    entries
        .iter()
        .map(|(tag, green, red)| {
            (
                (*tag).to_owned(),
                Runs {
                    green: *green,
                    red: red.iter().map(|test| (*test).to_owned()).collect(),
                },
            )
        })
        .collect()
}

/// A Playwright JSON report as the reporter writes it: file suites with
/// specs, a nested `describe` suite, one test per project.
const REPORT: &str = r#"{
  "config": {},
  "suites": [{
    "title": "a.spec.ts",
    "specs": [
      {"title": "creates @WI-01.1", "tags": ["WI-01.1"], "tests": [
        {"projectName": "desktop", "status": "expected"},
        {"projectName": "phone", "status": "flaky"}]},
      {"title": "breaks @WI-01.2", "tags": ["WI-01.2"], "tests": [
        {"projectName": "desktop", "status": "expected"},
        {"projectName": "phone", "status": "unexpected"}]},
      {"title": "waits @WI-01.3", "tags": ["WI-01.3"], "tests": [
        {"projectName": "desktop", "status": "skipped"}]},
      {"title": "desktop only @WI-01.4", "tags": ["WI-01.4"], "tests": [
        {"projectName": "desktop", "status": "expected"},
        {"projectName": "phone", "status": "skipped"}]},
      {"title": "untagged", "tags": [], "tests": [{"projectName": "desktop", "status": "unexpected"}]},
      {"title": "twice @WI-02.1 @WI-02.2", "tags": ["WI-02.1", "WI-02.2"], "tests": [
        {"projectName": "desktop", "status": "expected"}]}
    ],
    "suites": [{
      "title": "inner @UX-01.1",
      "specs": [
        {"title": "deep", "tags": ["@UX-01.1", "slow"], "tests": [{"projectName": "desktop", "status": "expected"}]},
        {"title": "none ran", "tags": ["UX-01.2"], "tests": []}
      ]
    }]
  }]
}"#;

#[test]
fn playwright_specs_count_green_red_and_skipped_per_tag() {
    let mut found = BTreeMap::new();
    playwright(REPORT, &mut found).unwrap();
    assert_eq!(
        found,
        runs(&[
            ("UX-01.1", 1, &[]),
            ("UX-01.2", 0, &[]),
            ("WI-01.1", 1, &[]),
            ("WI-01.2", 0, &["breaks @WI-01.2"]),
            ("WI-01.3", 0, &[]),
            ("WI-01.4", 1, &[]),
            (
                "WI-02.1",
                0,
                &["twice @WI-02.1 @WI-02.2 (carries WI-02.1, WI-02.2, one tag per test)"]
            ),
            (
                "WI-02.2",
                0,
                &["twice @WI-02.1 @WI-02.2 (carries WI-02.1, WI-02.2, one tag per test)"]
            ),
        ])
    );
    // The N and the V3 run add up.
    playwright(REPORT, &mut found).unwrap();
    assert_eq!(found["WI-01.1"].green, 2);
    assert!(playwright("not json", &mut found).is_err());
}

#[test]
fn libtest_lines_count_by_the_tag_of_the_function_name() {
    let log = "running 4 tests\n\
               test okr::creates_req_str_08_1 ... ok\n\
               test breaks_req_str_08_2 ... FAILED\n\
               test slow_req_str_08_3 ... ignored\n\
               test slow_req_str_08_3 ... ignored, needs docker\n\
               test untagged ... FAILED\n\
               test a::b_req_str_08_1 ... ok\n\
               test str_08_4 ... ok\n\
               test result: ok. 2 passed\n";
    let mut found = BTreeMap::new();
    libtest(log, &mut found);
    assert_eq!(
        found,
        runs(&[
            ("STR-08.1", 2, &[]),
            ("STR-08.2", 0, &["breaks_req_str_08_2"]),
            ("STR-08.3", 0, &[])
        ])
    );
}

#[test]
fn a_test_row_needs_a_green_run_and_no_red_one() {
    let rows = rows(&[
        "| WI-01.1 | a | test |",
        "| WI-01.2 | b | test |",
        "| WI-01.3 | c | test |",
        "| WI-01.4 | d | gap #1 |",
        "| WI-01.5 | e | test |",
        "| WI-02 | e | later #2 |",
    ]);
    // WI-01.5's wording was "c" when its test was tagged: stale, no proof.
    let found = runs(&[
        ("WI-01.1:cd20", 1, &[]),
        ("WI-01.2:cae9", 3, &["x @WI-01.2:cae9"]),
        ("WI-01.3:ca5e", 0, &[]),
        ("WI-01.5:ca5e", 1, &[]),
    ]);
    assert_eq!(
        check(&rows, &found),
        [
            "x @WI-01.2:cae9: the test of WI-01.2:cae9 ran red",
            "okf/requirements/acceptance.md: WI-01.3 is marked test, but no test of it ran green",
            "okf/requirements/acceptance.md: WI-01.5 is marked test, but no test of it ran green",
        ]
    );
    assert_eq!(
        check(&rows, &BTreeMap::new()),
        [
            "okf/requirements/acceptance.md: WI-01.1 is marked test, but no test of it ran green",
            "okf/requirements/acceptance.md: WI-01.2 is marked test, but no test of it ran green",
            "okf/requirements/acceptance.md: WI-01.3 is marked test, but no test of it ran green",
            "okf/requirements/acceptance.md: WI-01.5 is marked test, but no test of it ran green",
        ]
    );
}

fn sequence(name: &str, tagged: bool, steps: &str) -> Sequence {
    Sequence {
        name: name.to_owned(),
        tagged,
        steps: steps.split(' ').map(str::to_owned).collect(),
    }
}

#[test]
fn sequences_come_from_the_first_test_of_each_spec_that_ran() {
    let json = r#"{"suites": [{"title": "a.spec.ts", "specs": [
        {"title": "one @WI-01.1:cd20", "tests": [
            {"status": "skipped", "annotations": [{"type": "request-sequence", "description": "GET /skipped"}]},
            {"status": "expected", "annotations": [{"type": "other", "description": "x"},
                             {"type": "request-sequence", "description": "GET /a > POST /b/:n"}]},
            {"status": "expected", "annotations": [{"type": "request-sequence", "description": "GET /phone"}]}]},
        {"title": "none", "tests": [{"status": "expected", "annotations": []}]},
        {"title": "no tests", "tests": []}
    ], "suites": [{"title": "signed in", "specs": [
        {"title": "deep", "tags": ["UX-01.1:cd20"], "tests": [{"status": "expected", "annotations": [],
            "results": [{"annotations": [{"type": "request-sequence", "description": ""}]}]}]},
        {"title": "untagged", "tests": [{"status": "unexpected",
            "results": [{"annotations": [{"type": "request-sequence", "description": "GET /c"}]}]}]}
    ]}]}]}"#;
    assert_eq!(
        sequences(json).unwrap(),
        [
            Sequence {
                name: "a.spec.ts > one @WI-01.1:cd20".to_owned(),
                tagged: true,
                steps: vec!["GET /a".to_owned(), "POST /b/:n".to_owned()],
            },
            Sequence {
                name: "a.spec.ts > signed in > deep".to_owned(),
                tagged: true,
                steps: vec![],
            },
            Sequence {
                name: "a.spec.ts > signed in > untagged".to_owned(),
                tagged: false,
                steps: vec!["GET /c".to_owned()],
            },
        ]
    );
    assert!(sequences("{").is_err());
}

#[test]
fn a_tagged_test_and_one_with_nearly_the_same_pages_and_calls_are_duplicate_candidates() {
    let ten = "a b c d e f g h i j k";
    let found = duplicates(&[
        sequence("x: one", true, ten),
        // Ten of eleven step pairs shared: a candidate.
        sequence("x: two", false, &format!("{ten} l")),
        // Eight of eleven shared: different enough.
        sequence("x: three", false, "a b c d e f g h i z y"),
        // Too short to say anything, even when equal.
        sequence("x: short", true, "a b c"),
        sequence("x: short too", true, "a b c"),
        // The same test in the N and the V3 report is no duplicate.
        sequence("x: one", true, ten),
        // Two untagged tests (walks over every page) are no candidates.
        sequence("y: walk", false, "p q r s t"),
        sequence("y: walk again", false, "p q r s t"),
    ]);
    assert_eq!(
        found,
        ["possible duplicate tests, same pages and calls: x: one and x: two"]
    );
    assert_eq!(
        duplicates(&[sequence("y: a", false, "a b c d"), sequence("y: b", true, "a b c d")]),
        ["possible duplicate tests, same pages and calls: y: a and y: b"]
    );
}
