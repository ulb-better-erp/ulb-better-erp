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
