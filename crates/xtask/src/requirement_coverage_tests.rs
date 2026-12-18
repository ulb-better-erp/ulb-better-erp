use super::*;
use crate::requirement_tests::ledger;

fn page(rows: &[&str]) -> Vec<(String, String)> {
    vec![
        (
            "okf/requirements/acceptance.md".to_owned(),
            format!(
                "---\ntype: Requirements Acceptance\n---\n\n| ID | Criterion | Release 1 |\n|---|---|---|\n{}\n",
                rows.join("\n")
            ),
        ),
        (
            "okf/requirements/other.md".to_owned(),
            "---\ntype: Requirements Source\n---\n\n| STR-01.1 | x | gap #1 |\n".to_owned(),
        ),
        (
            "okf/broken.md".to_owned(),
            "no front matter | STR-01.1 | gap #1 |".to_owned(),
        ),
    ]
}

fn rows() -> Vec<Row> {
    ledger(&page(&[
        "| STR-01.1 | a | test |",
        "| STR-01.2 | b | gap #98 |",
        "| STR-02.1 | c | test |",
        "| STR-03 | d | gap #99 |",
        "| WI-01 | e | later #7 |",
        "| WI-02 | f | replaced by WI-03 |",
        "| WI-03.1 | g | gap  #12x |",
        "| WI-04.x | h | test |",
        "| text | no id | test |",
    ]))
}

#[test]
fn the_ledger_reads_scope_and_issue_of_each_row_of_acceptance_pages_only() {
    let found = rows();
    let view: Vec<(&str, bool, bool, Option<u64>)> = found
        .iter()
        .map(|row| (row.id.as_str(), row.in_release, row.marked_test, row.issue))
        .collect();
    assert_eq!(
        view,
        vec![
            ("STR-01.1", true, true, None),
            ("STR-01.2", true, false, Some(98)),
            ("STR-02.1", true, true, None),
            ("STR-03", true, false, Some(99)),
            ("WI-01", false, false, Some(7)),
            ("WI-02", false, false, None),
            ("WI-03.1", true, false, Some(12)),
        ]
    );
    assert!(found.iter().all(|row| row.page == "okf/requirements/acceptance.md"));
}

#[test]
fn a_gap_or_later_row_of_a_closed_issue_fails() {
    let closed = BTreeSet::from([98, 7, 5]);
    assert_eq!(
        closed_gaps(&rows(), &closed),
        vec![
            "okf/requirements/acceptance.md: STR-01.2 names the closed issue #98: add the test that names it, or name the open issue that builds it",
            "okf/requirements/acceptance.md: WI-01 names the closed issue #7: add the test that names it, or name the open issue that builds it",
        ]
    );
    assert_eq!(closed_gaps(&rows(), &BTreeSet::new()), Vec::<String>::new());
}

#[test]
fn squash_merges_name_the_issue_they_build() {
    let log = "strategy-okr: check-in report (#99) (#726)\n\
               okf: strategy-okr architecture page (docs of #98) (#428)\n\
               okf: a page (#5) (#6)\n\
               Warehouse layers (#376) (#634)  \n\
               fix: no issue (#700)\n\
               title (#x) (#701)\n\
               title (#8) (#y)\n\
               title (#9) trailing (#702)\n\
               plain subject\n";
    assert_eq!(built_issues(log), BTreeSet::from([99, 376]));
}

#[test]
fn gap_criteria_of_a_built_issue_are_warned_per_issue() {
    let built = BTreeSet::from([98, 99, 7, 12, 1]);
    assert_eq!(
        built_gaps(&rows(), &built),
        vec![
            "#12 has merged code, but no test names WI-03.1: mark its tests with `// req:` and flip the rows",
            "#98 has merged code, but no test names STR-01.2: mark its tests with `// req:` and flip the rows",
        ]
    );
}

#[test]
fn a_built_requirement_must_be_split_into_criteria() {
    let built = BTreeSet::from([98, 99, 7, 12, 1]);
    assert_eq!(
        unsplit_built(&rows(), &built),
        vec![
            "okf/requirements/acceptance.md: STR-03 is one gap row, but #99 has merged code: split it into its criteria \
             (STR-03.1, STR-03.2, ...), each aspect its own row"
        ]
    );
    assert_eq!(unsplit_built(&rows(), &BTreeSet::from([98, 12])), Vec::<String>::new());
}

#[test]
fn coverage_counts_criteria_and_ids_per_group() {
    let (groups, total) = coverage(&rows());
    let str_counts = Counts {
        criteria: 4,
        tested: 2,
        ids: 3,
        ids_tested: 1,
        ids_partly: 1,
        ids_unsplit: 1,
    };
    let wi_counts = Counts {
        criteria: 1,
        tested: 0,
        ids: 1,
        ids_tested: 0,
        ids_partly: 0,
        ids_unsplit: 0,
    };
    assert_eq!(groups.get("STR"), Some(&str_counts));
    assert_eq!(groups.get("WI"), Some(&wi_counts));
    assert_eq!(groups.len(), 2);
    assert_eq!(
        total,
        Counts {
            criteria: 5,
            tested: 2,
            ids: 4,
            ids_tested: 1,
            ids_partly: 1,
            ids_unsplit: 1
        }
    );
    assert_eq!(total.per_mille(), 400);
    assert_eq!(
        Counts {
            criteria: 3,
            tested: 2,
            ..Counts::default()
        }
        .per_mille(),
        666
    );
    assert_eq!(Counts::default().per_mille(), 0);
}

#[test]
fn the_report_lists_groups_total_and_on_request_the_gaps() {
    let short = report(&rows(), false);
    assert_eq!(
        short,
        "requirement coverage of the release\n\
         STR         2/4    criteria tested ( 50.0 %)  IDs: 1 tested, 1 partly, 1 untested (1 not split) of 3\n\
         WI          0/1    criteria tested (  0.0 %)  IDs: 0 tested, 0 partly, 1 untested (0 not split) of 1\n\
         total       2/5    criteria tested ( 40.0 %)  IDs: 1 tested, 1 partly, 2 untested (1 not split) of 4\n"
    );
    assert_eq!(
        report(&rows(), true),
        format!("{short}gaps by issue\n#12: WI-03.1\n#98: STR-01.2\n#99: STR-03\n")
    );
}

#[test]
fn an_id_is_partly_tested_only_between_none_and_all_of_its_rows() {
    let rows = ledger(&page(&[
        "| GRD-01.1 | a | test |",
        "| GRD-02.1 | b | test |",
        "| GRD-02.2 | c | test |",
        "| GRD-03.1 | d | test |",
        "| GRD-03.2 | e | gap #4 |",
    ]));
    let (_, total) = coverage(&rows);
    assert_eq!((total.ids, total.ids_tested, total.ids_partly), (3, 2, 1));
}

#[test]
fn every_aspect_of_a_requirement_needs_a_test_of_its_own() {
    let okf = vec![
        (
            "okf/requirements/source.md".to_owned(),
            "---\ntype: Requirements Source\n---\n\n### WI-01 A\n\n### UX-01 B\n\n### KPI-01 C\n".to_owned(),
        ),
        (
            "okf/requirements/acceptance.md".to_owned(),
            "---\ntype: Requirements Acceptance\n---\n\n| ID | C | R |\n|---|---|---|\n\
             | WI-01.1 | a | test |\n| WI-01.2 | b | test |\n| WI-01.3 | c | test |\n\
             | UX-01.1 | d | test |\n| KPI-01.1 | e | test |\n| KPI-01.2 | f | gap #3 |\n"
                .to_owned(),
        ),
    ];
    let test = |marker: &str| format!("// req: {marker}\n#[test]\nfn t() {{}}\n");
    let tests = vec![
        // WI-01.1 and .2 share their only test; .3 has one of its own. Other
        // requirements in one marker do not count; a requirement with one
        // criterion is its own aspect.
        ("tests/a.rs".to_owned(), test("WI-01.1, WI-01.2, UX-01.1")),
        ("tests/b.rs".to_owned(), test("WI-01.3, KPI-01.1")),
        (
            "tests/c.rs".to_owned(),
            format!("// req: WI-01.2\nfn helper() {{}}\n{}", test("UX-01.1")),
        ),
    ];
    let problems = crate::requirement_tests::check(&okf, &tests).0;
    let own: Vec<&String> = problems
        .iter()
        .filter(|problem| problem.contains("of its own"))
        .collect();
    assert_eq!(
        own,
        [
            "okf/requirements/acceptance.md: WI-01.1 has no test of its own: every test naming it names another \
             criterion of WI-01 too; give this aspect its own test",
            "okf/requirements/acceptance.md: WI-01.2 has no test of its own: every test naming it names another \
             criterion of WI-01 too; give this aspect its own test",
        ]
    );
}

#[test]
fn only_end_to_end_feature_and_integration_tests_prove_a_criterion() {
    let okf = vec![
        (
            "okf/requirements/source.md".to_owned(),
            "---\ntype: Requirements Source\n---\n\n### WI-01 A\n".to_owned(),
        ),
        (
            "okf/requirements/acceptance.md".to_owned(),
            "---\ntype: Requirements Acceptance\n---\n\n| ID | C | R |\n|---|---|---|\n| WI-01.1 | a | test |\n"
                .to_owned(),
        ),
    ];
    let rust = "// req: WI-01.1\n#[test]\nfn t() {}\n";
    let script = "// req: WI-01.1\nit('x', () => {});\n";
    for path in [
        "tests/a.rs",
        "crates/loadtest/tests/run.rs",
        "crates/bundles/board/tests/a.rs",
    ] {
        let tests = vec![(path.to_owned(), rust.to_owned())];
        assert_eq!(
            crate::requirement_tests::check(&okf, &tests).0,
            Vec::<String>::new(),
            "{path}"
        );
    }
    let e2e = vec![("e2e/tests/a.spec.ts".to_owned(), script.replace("it(", "test("))];
    assert_eq!(crate::requirement_tests::check(&okf, &e2e).0, Vec::<String>::new());
    for (path, text) in [
        ("crates/bundles/x/src/a_tests.rs", rust),
        ("src/a.rs", rust),
        ("resources/js/a.test.ts", script),
        ("resources/js/tests/a.test.ts", script),
        ("crates/core/src/tests/a.rs", rust),
    ] {
        let tests = vec![(path.to_owned(), text.to_owned())];
        assert_eq!(
            crate::requirement_tests::check(&okf, &tests).0,
            ["okf/requirements/acceptance.md: WI-01.1 is marked test, but no test names it"],
            "{path}"
        );
    }
}
