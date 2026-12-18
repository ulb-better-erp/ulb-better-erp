//! Every requirement is split into acceptance criteria, and every criterion
//! of the release has a test that names it.
//!
//! Found 2026-12-14 (owner: "kannst du tests für die anforderungen und
//! dessen listen erstellen? sodass du dir sicher bist, dass der erste release
//! fertig ist"): `requirement-trace` proves that every requirement ID reached
//! an issue or a page, but not that any test checks the behaviour. A closed
//! issue is no proof that the feature works.
//!
//! The pages of type `Requirements Acceptance` (the main page and one page
//! per feature area, so that lanes adding requirements do not all edit one
//! shared list) have tables whose first cell is a requirement ID (`WI-07`)
//! or a criterion of it (`WI-07.1`), and whose last cell is the release
//! scope:
//!
//! * `test`: the criterion is in the release and a test names it;
//! * `gap #n`: in the release, but no test yet (feature or test missing);
//!   the issue builds it. A whole requirement can be a gap while nothing of
//!   it is built; it is split into criteria when it is;
//! * `later #n`: deferred to a later release, with the issue that builds it;
//! * `replaced` or `not product`: only on a whole requirement, with the
//!   page that says why.
//!
//! A test names criteria with a comment line `// req: WI-07.1, UX-05.2`
//! directly above it (blank, comment and attribute lines may stand between):
//! a Rust function with `#[test]`, `#[tokio::test]` or `#[laravel::test]`
//! and without `#[ignore]`, a Playwright `test(` or `test.describe(`, or a
//! Vitest `it(`, `test(` or `describe(` (never `.skip`, `.only` or `.fixme`).
//!
//! Fails on: no page, a defined ID without a row, a row of an unknown ID, an
//! ID with both a whole row and criteria, a doubled row (also across pages), an unknown scope, `test`
//! without a test, `gap` or `later` with a test (the row moves to `test`,
//! so the list of gaps only shrinks), a marker that names no criterion and
//! a marker that stands above no test.

use std::collections::{BTreeMap, BTreeSet};

use crate::frontmatter;
use crate::requirement_trace::{defined_ids, is_id};

/// The release scope of one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// In the release, a test names it.
    Test,
    /// In the release, not yet tested.
    Gap,
    /// Deferred to a later release.
    Later,
    /// Replaced by an owner decision, or not about the product.
    Out,
}

/// Counts of the criteria by scope, for the summary line.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// Criteria in the release with a test.
    pub tested: usize,
    /// Criteria in the release without a test.
    pub gaps: usize,
    /// Criteria and requirements deferred to a later release.
    pub later: usize,
}

/// One marker `// req: ...` found in a test file.
#[derive(Debug, PartialEq, Eq)]
struct Marker {
    /// `path:line` of the marker.
    place: String,
    /// The criteria it names.
    names: Vec<String>,
    /// Whether a test follows it.
    on_test: bool,
}

/// Problems and summary for the OKF pages `okf` and the test sources
/// `tests` (path and text of each).
#[must_use]
pub fn check(okf: &[(String, String)], tests: &[(String, String)]) -> (Vec<String>, Summary) {
    let mut problems = Vec::new();
    let mut pages: Vec<(&String, &str)> = okf
        .iter()
        .filter_map(|(path, text)| {
            let doc = frontmatter::parse(text).ok()?;
            (doc.fields.get("type").copied() == Some("Requirements Acceptance")).then_some((path, doc.body))
        })
        .collect();
    // The main page has the shortest path (`acceptance.md` before
    // `acceptance-<area>.md`): it names the problems of a missing row.
    pages.sort_by_key(|(path, _)| (path.len(), *path));
    let Some((main, _)) = pages.first() else {
        problems.push("okf: no page of type Requirements Acceptance".to_owned());
        return (problems, Summary::default());
    };
    let mut rows = BTreeMap::new();
    for (page, body) in &pages {
        collect_rows(page, body, &mut rows, &mut problems);
    }
    let defined = defined_ids(okf);
    problems.extend(coverage_of_ids(main, &rows, &defined));
    let markers: Vec<Marker> = tests.iter().flat_map(|(path, text)| markers(path, text)).collect();
    let tested = tested(&markers, &rows, &mut problems);
    let own = aspects_apart(&markers, &rows, &tested, &mut problems);
    let summary = judge(&rows, &tested, &own, &mut problems);
    (problems, summary)
}

/// Each aspect of a requirement is proven on its own (owner 2026-12-18:
/// "wenn die Anforderungen verschiedene Aspekte haben, sollten das eben auch
/// verschiedene Tests prüfen"): a `test` criterion of a requirement with
/// several criteria needs a test whose marker names no other criterion of
/// that requirement. One test may still name criteria of other requirements.
/// Returns the criteria that have a test of their own.
/// A row without any test is already a problem of [`judge`]; a requirement
/// with one criterion passes, since no other criterion can share its test.
fn aspects_apart<'a>(
    markers: &'a [Marker],
    rows: &Rows<'_>,
    tested: &BTreeSet<&str>,
    problems: &mut Vec<String>,
) -> BTreeSet<&'a str> {
    let id_of = |name: &str| name.split_once('.').map_or(name, |(id, _)| id).to_owned();
    let mut own: BTreeSet<&str> = BTreeSet::new();
    for marker in markers.iter().filter(|marker| marker.on_test && proves(marker)) {
        for name in &marker.names {
            let id = id_of(name);
            if marker.names.iter().filter(|other| id_of(other) == id).count() == 1 {
                own.insert(name.as_str());
            }
        }
    }
    problems.extend(
        rows.iter()
            .filter(|(row, (scope, _))| *scope == Scope::Test && tested.contains(*row) && !own.contains(*row))
            .map(|(row, (_, page))| {
                format!(
                    "{page}: {row} has no test of its own: every test naming it names another criterion of {} too; \
                     give this aspect its own test",
                    id_of(row)
                )
            }),
    );
    own
}

/// One row of the acceptance pages as the coverage report reads it
/// (`crate::requirement_coverage`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// `WI-07` for a whole requirement, `WI-07.1` for a criterion.
    pub id: String,
    /// In the release (`test` or `gap`), and not deferred or out.
    pub in_release: bool,
    /// The scope is `test`.
    pub marked_test: bool,
    /// The issue a `gap #n` or `later #n` row names.
    pub issue: Option<u64>,
    /// The page the row stands on.
    pub page: String,
}

/// The rows of every acceptance page among `okf` (problems are left to
/// [`check`]).
#[must_use]
pub fn ledger(okf: &[(String, String)]) -> Vec<Row> {
    let mut found = Vec::new();
    for (path, text) in okf {
        let Ok(doc) = frontmatter::parse(text) else { continue };
        if doc.fields.get("type").copied() != Some("Requirements Acceptance") {
            continue;
        }
        let mut rows = BTreeMap::new();
        collect_rows(path, doc.body, &mut rows, &mut Vec::new());
        for line in doc.body.lines() {
            let Some(cells) = cells(line) else { continue };
            let (Some(first), Some(last)) = (cells.first(), cells.last()) else {
                continue;
            };
            let Some((scope, _)) = rows.get(first) else { continue };
            found.push(Row {
                id: (*first).to_owned(),
                in_release: matches!(scope, Scope::Test | Scope::Gap),
                marked_test: *scope == Scope::Test,
                issue: issue_of(last),
                page: path.clone(),
            });
        }
    }
    found
}

/// The issue number of a `gap #n` or `later #n` cell.
fn issue_of(cell: &str) -> Option<u64> {
    let rest = cell.strip_prefix("gap ").or_else(|| cell.strip_prefix("later "))?;
    let digits: String = rest
        .trim_start()
        .strip_prefix('#')?
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok()
}

/// One row of an acceptance page: its scope and the page it stands on.
type Rows<'a> = BTreeMap<&'a str, (Scope, &'a str)>;

/// The criteria named by a marker above a test; a marker above no test or
/// naming no criterion is a problem.
fn tested<'a>(markers: &'a [Marker], rows: &Rows<'_>, problems: &mut Vec<String>) -> BTreeSet<&'a str> {
    let mut tested = BTreeSet::new();
    for marker in markers {
        if !marker.on_test {
            problems.push(format!("{}: the marker stands above no test", marker.place));
        }
        for name in &marker.names {
            if !name.contains('.') || !rows.contains_key(name.as_str()) {
                problems.push(format!(
                    "{}: {name} is no criterion of an acceptance page",
                    marker.place
                ));
            } else if marker.on_test && proves(marker) {
                tested.insert(name.as_str());
            }
        }
    }
    tested
}

/// Compares each row's scope with its tests and counts the rows.
/// A `gap` or `later` row moves to `test` once a test of its own names
/// it; a test it shares with a sibling criterion leaves it a gap.
fn judge(rows: &Rows<'_>, tested: &BTreeSet<&str>, own: &BTreeSet<&str>, problems: &mut Vec<String>) -> Summary {
    let mut summary = Summary::default();
    for (id, (scope, page)) in rows {
        let has_test = tested.contains(id);
        match scope {
            Scope::Test if !has_test => problems.push(format!("{page}: {id} is marked test, but no test names it")),
            Scope::Gap | Scope::Later if own.contains(id) => {
                problems.push(format!("{page}: {id} has a test now, mark it test"));
            }
            _ => {}
        }
        match scope {
            Scope::Test => summary.tested += 1,
            Scope::Gap => summary.gaps += 1,
            Scope::Later => summary.later += 1,
            Scope::Out => {}
        }
    }
    summary
}

/// Adds the rows of one acceptance page: ID or criterion and its scope.
fn collect_rows<'a>(page: &'a str, body: &'a str, rows: &mut Rows<'a>, problems: &mut Vec<String>) {
    for line in body.lines() {
        let Some(cells) = cells(line) else { continue };
        let (Some(first), Some(last)) = (cells.first(), cells.last()) else {
            continue;
        };
        let (id, criterion) = first.split_once('.').map_or((*first, None), |(id, n)| (id, Some(n)));
        if !is_id(id) {
            continue;
        }
        if criterion.is_some_and(|n| n.is_empty() || !n.bytes().all(|byte| byte.is_ascii_digit())) {
            problems.push(format!("{page}: {first} is no criterion (ID.number)"));
            continue;
        }
        let Some(scope) = scope(last, criterion.is_some()) else {
            problems.push(format!("{page}: {first} has no valid scope: {last}"));
            continue;
        };
        if let Some((_, other)) = rows.insert(*first, (scope, page)) {
            if other == page {
                problems.push(format!("{page}: {first} has more than one row"));
            } else {
                problems.push(format!("{page}: {first} has a row on {other} too"));
            }
        }
    }
}

/// The scope of a last cell; `test` only for criteria, `replaced` and `not
/// product` only for whole requirements.
fn scope(cell: &str, criterion: bool) -> Option<Scope> {
    let names_issue = |rest: &str| {
        rest.trim_start()
            .strip_prefix('#')
            .is_some_and(|number| number.starts_with(|c: char| c.is_ascii_digit()))
    };
    if cell == "test" {
        return criterion.then_some(Scope::Test);
    }
    if let Some(rest) = cell.strip_prefix("gap ") {
        return names_issue(rest).then_some(Scope::Gap);
    }
    if let Some(rest) = cell.strip_prefix("later ") {
        return names_issue(rest).then_some(Scope::Later);
    }
    (!criterion && (cell.starts_with("replaced") || cell.starts_with("not product"))).then_some(Scope::Out)
}

/// Every defined ID has rows, either one whole row or criteria; no row
/// names an undefined ID.
fn coverage_of_ids(page: &str, rows: &Rows<'_>, defined: &BTreeSet<String>) -> Vec<String> {
    let mut problems = Vec::new();
    let mut whole: BTreeSet<&str> = BTreeSet::new();
    let mut parted: BTreeSet<&str> = BTreeSet::new();
    for row in rows.keys() {
        match row.split_once('.') {
            Some((id, _)) => parted.insert(id),
            None => whole.insert(row),
        };
    }
    for id in whole.union(&parted) {
        if !defined.contains(*id) {
            problems.push(format!("{page}: {id} is defined on no requirements page"));
        }
    }
    for id in whole.intersection(&parted) {
        problems.push(format!("{page}: {id} has a whole row and criteria, keep one"));
    }
    for id in defined {
        if !whole.contains(id.as_str()) && !parted.contains(id.as_str()) {
            problems.push(format!("{page}: no row for {id}"));
        }
    }
    problems
}

/// The trimmed cells of a table row; `None` for other lines.
fn cells(line: &str) -> Option<Vec<&str>> {
    let inner = line.trim().strip_prefix('|')?.strip_suffix('|')?;
    Some(inner.split('|').map(str::trim).collect())
}

/// Whether a marker's test proves a criterion: an end-to-end test
/// (Playwright under `e2e/`), a feature test under `tests/` that drives
/// the whole application through its doors (HTTP, MCP, console), or a
/// crate's integration test (`crates/<crate>/tests/`, e.g. the load test run
/// against the application). A marker
/// on a unit test (`src/`, a crate's own tests, Vitest) is allowed but
/// proves nothing (owner 2026-12-18: "das wären e2e tests oder? das sind
/// keine unit tests").
fn proves(marker: &Marker) -> bool {
    let crate_tests = marker
        .place
        .strip_prefix("crates/")
        .and_then(|rest| rest.split_once("/tests/"))
        .is_some_and(|(krate, _)| !krate.split('/').any(|part| part == "src"));
    marker.place.starts_with("e2e/") || marker.place.starts_with("tests/") || crate_tests
}

/// The markers `// req: A-01.1, B-02.3` of a test file and whether a test
/// follows each.
fn markers(path: &str, text: &str) -> Vec<Marker> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            let list = line.trim().strip_prefix("// req:")?;
            let names = list
                .split(',')
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect();
            Some(Marker {
                place: format!("{path}:{}", index + 1),
                names,
                on_test: test_follows(&lines[index + 1..]),
            })
        })
        .collect()
}

/// Whether the first code line after blank, comment and attribute lines
/// starts a test: a Rust test attribute (without `#[ignore]`) before the
/// function, or a Playwright or Vitest `test(`, `test.describe(`, `it(` or
/// `describe(`.
fn test_follows(lines: &[&str]) -> bool {
    let mut rust_test = false;
    for line in lines.iter().map(|line| line.trim()) {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if line.starts_with("#[") {
            if line.starts_with("#[ignore") {
                return false;
            }
            rust_test |= ["#[test]", "#[tokio::test", "#[laravel::test"]
                .iter()
                .any(|attribute| line.starts_with(attribute));
            continue;
        }
        let function = ["fn ", "async fn ", "pub fn ", "pub async fn "]
            .iter()
            .any(|start| line.starts_with(start));
        let script = ["test(", "test.describe(", "it(", "describe("]
            .iter()
            .any(|start| line.starts_with(start));
        return (rust_test && function) || script;
    }
    false
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    fn file(path: &str, text: &str) -> (String, String) {
        (path.to_owned(), text.to_owned())
    }

    fn source(ids: &[&str]) -> (String, String) {
        let body = ids.iter().fold(String::new(), |mut body, id| {
            let _ = write!(body, "### {id} Titel\n\nText.\n\n");
            body
        });
        file(
            "okf/requirements/source.md",
            &format!("---\ntype: Requirements Source\n---\n\n{body}"),
        )
    }

    fn acceptance(rows: &[&str]) -> (String, String) {
        file(
            "okf/requirements/acceptance.md",
            &format!(
                "---\ntype: Requirements Acceptance\n---\n\n| ID | Criterion | Release 1 |\n|---|---|---|\n{}\n",
                rows.join("\n")
            ),
        )
    }

    fn rust_test(marker: &str) -> String {
        format!("{marker}\n#[laravel::test]\nasync fn works(app: App) {{}}\n")
    }

    fn run(okf: &[(String, String)], tests: &[(String, String)]) -> Vec<String> {
        check(okf, tests).0
    }

    #[test]
    fn tested_gaps_later_and_out_pass_and_are_counted() {
        let okf = vec![
            source(&["WI-01", "WI-02", "GRD-02", "VOR-01"]),
            acceptance(&[
                "| WI-01.1 | Short info | test |",
                "| WI-01.2 | Full page | gap #22 |",
                "| WI-02 | Chat | later #15 |",
                "| GRD-02 | SQLite | replaced by PostgreSQL |",
                "| VOR-01 | Rounds | not product |",
            ]),
        ];
        let tests = vec![file("tests/a.rs", &rust_test("// req: WI-01.1"))];
        let (problems, summary) = check(&okf, &tests);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            summary,
            Summary {
                tested: 1,
                gaps: 1,
                later: 1
            }
        );
    }

    #[test]
    fn a_test_row_without_a_test_fails_and_a_gap_with_one_must_move() {
        let okf = vec![
            source(&["WI-01"]),
            acceptance(&[
                "| WI-01.1 | a | test |",
                "| WI-01.2 | b | gap #1 |",
                "| WI-01.3 | c | later #2 |",
            ]),
        ];
        let tests = vec![
            file("e2e/tests/a.spec.ts", "// req: WI-01.2\ntest('x', async () => {});\n"),
            file("e2e/tests/b.spec.ts", "// req: WI-01.3\ntest('y', async () => {});\n"),
            // A test shared by two criteria of one requirement moves neither.
            file(
                "e2e/tests/c.spec.ts",
                "// req: WI-01.1, WI-01.2\ntest('z', async () => {});\n",
            ),
        ];
        assert_eq!(
            run(&okf, &tests),
            [
                "okf/requirements/acceptance.md: WI-01.1 has no test of its own: every test naming it names another \
                 criterion of WI-01 too; give this aspect its own test",
                "okf/requirements/acceptance.md: WI-01.2 has a test now, mark it test",
                "okf/requirements/acceptance.md: WI-01.3 has a test now, mark it test",
            ]
        );
    }

    #[test]
    fn every_defined_id_needs_rows_and_rows_need_defined_ids() {
        let okf = vec![
            source(&["WI-01", "WI-02", "WI-03"]),
            acceptance(&[
                "| WI-01 | a | later #1 |",
                "| WI-01.1 | a | later #1 |",
                "| WI-02.1 | b | later #1 |",
                "| XY-99.1 | c | later #1 |",
            ]),
        ];
        assert_eq!(
            run(&okf, &[]),
            [
                "okf/requirements/acceptance.md: XY-99 is defined on no requirements page",
                "okf/requirements/acceptance.md: WI-01 has a whole row and criteria, keep one",
                "okf/requirements/acceptance.md: no row for WI-03",
            ]
        );
    }

    #[test]
    fn scopes_are_checked_per_kind_of_row() {
        let okf = vec![
            source(&["A-01", "AB-01", "AB-02", "AB-03", "AB-04", "AB-05", "AB-06", "AB-07"]),
            acceptance(&[
                "| AB-01 | whole | test |",
                "| AB-02 | whole | gap #3 |",
                "| AB-07 | whole | gap three |",
                "| AB-03.1 | part | replaced |",
                "| AB-04.1 | part | gap 3 |",
                "| AB-05.1 | part | later soon |",
                "| AB-06.x | part | test |",
                "| AB-06.1 | part | later #4 |",
                "| AB-06.1 | part | later #4 |",
                "| AB-06. | part | later #4 |",
                "| A-01 | not an ID | anything |",
            ]),
        ];
        assert_eq!(
            run(&okf, &[]),
            [
                "okf/requirements/acceptance.md: AB-01 has no valid scope: test",
                "okf/requirements/acceptance.md: AB-07 has no valid scope: gap three",
                "okf/requirements/acceptance.md: AB-03.1 has no valid scope: replaced",
                "okf/requirements/acceptance.md: AB-04.1 has no valid scope: gap 3",
                "okf/requirements/acceptance.md: AB-05.1 has no valid scope: later soon",
                "okf/requirements/acceptance.md: AB-06.x is no criterion (ID.number)",
                "okf/requirements/acceptance.md: AB-06.1 has more than one row",
                "okf/requirements/acceptance.md: AB-06. is no criterion (ID.number)",
                "okf/requirements/acceptance.md: no row for AB-01",
                "okf/requirements/acceptance.md: no row for AB-03",
                "okf/requirements/acceptance.md: no row for AB-04",
                "okf/requirements/acceptance.md: no row for AB-05",
                "okf/requirements/acceptance.md: no row for AB-07",
            ]
        );
    }

    #[test]
    fn a_marker_must_name_a_criterion_and_stand_above_a_test() {
        let okf = vec![source(&["WI-01"]), acceptance(&["| WI-01.1 | a | test |"])];
        let tests = vec![
            file("tests/a.rs", &rust_test("// req: WI-01.1")),
            file("tests/b.rs", &rust_test("// req: WI-01, WI-01.2,")),
            file("tests/c.rs", "// req: WI-01.1\nfn helper() {}\n"),
            file("tests/d.rs", "// req: WI-01.1\n#[test]\n#[ignore]\nfn skipped() {}\n"),
            file("e2e/tests/e.spec.ts", "// req: WI-01.1\ntest.skip('x', () => {});\n"),
        ];
        assert_eq!(
            run(&okf, &tests),
            [
                "tests/b.rs:1: WI-01 is no criterion of an acceptance page",
                "tests/b.rs:1: WI-01.2 is no criterion of an acceptance page",
                "tests/c.rs:1: the marker stands above no test",
                "tests/d.rs:1: the marker stands above no test",
                "e2e/tests/e.spec.ts:1: the marker stands above no test",
            ]
        );
    }

    #[test]
    fn a_marker_above_no_test_does_not_count_as_a_test() {
        let okf = vec![source(&["WI-01"]), acceptance(&["| WI-01.1 | a | test |"])];
        let tests = vec![file("tests/c.rs", "// req: WI-01.1\nfn helper() {}\n")];
        assert_eq!(
            run(&okf, &tests),
            [
                "tests/c.rs:1: the marker stands above no test",
                "okf/requirements/acceptance.md: WI-01.1 is marked test, but no test names it",
            ]
        );
    }

    #[test]
    fn no_acceptance_page_fails() {
        assert_eq!(
            run(&[source(&["WI-01"])], &[]),
            ["okf: no page of type Requirements Acceptance"]
        );
    }

    fn area(rows: &[&str]) -> (String, String) {
        let (_, text) = acceptance(rows);
        file("okf/requirements/acceptance-area.md", &text)
    }

    #[test]
    fn rows_of_several_acceptance_pages_count_together() {
        // A feature area keeps its rows on its own page, so lanes adding
        // requirements do not all edit one shared list (shared-files check).
        let okf = vec![
            source(&["WI-01", "WI-02"]),
            acceptance(&["| WI-01 | Whole | gap #1 |"]),
            area(&["| WI-02.1 | Part | test |", "| WI-02.2 | Part | gap #2 |"]),
        ];
        let tests = vec![file("tests/a.rs", &rust_test("// req: WI-02.1"))];
        let (problems, summary) = check(&okf, &tests);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            summary,
            Summary {
                tested: 1,
                gaps: 2,
                later: 0
            }
        );

        let missing = vec![source(&["WI-01", "WI-02"]), area(&["| WI-02.1 | Part | gap #2 |"])];
        assert_eq!(
            run(&missing, &[]),
            ["okf/requirements/acceptance-area.md: no row for WI-01"]
        );
    }

    #[test]
    fn a_row_on_two_acceptance_pages_fails() {
        let okf = vec![
            source(&["WI-01"]),
            acceptance(&["| WI-01.1 | Part | gap #1 |"]),
            area(&["| WI-01.1 | Part | gap #1 |"]),
        ];
        assert_eq!(
            run(&okf, &[]),
            ["okf/requirements/acceptance-area.md: WI-01.1 has a row on okf/requirements/acceptance.md too"]
        );
    }

    #[test]
    fn tests_follow_through_comments_blank_lines_and_attributes() {
        for text in [
            "#[test]\nfn a() {}",
            "#[tokio::test]\nasync fn a() {}",
            "\n// why\n#[laravel::test(app = with_gitlab)]\n#[expect(x)]\npub async fn a() {}",
            "#[test]\npub fn a() {}",
            "#[laravel::test]\npub async fn a() {}",
            "test('a', async () => {})",
            "test.describe('a', () => {})",
            "it('a', () => {})",
            "describe('a', () => {})",
        ] {
            let lines: Vec<&str> = text.lines().collect();
            assert!(test_follows(&lines), "{text}");
        }
        for text in [
            "fn a() {}",
            "#[expect(x)]\nfn a() {}",
            "#[test]\n#[ignore = \"slow\"]\nfn a() {}",
            "#[test]\nconst A: u8 = 1;",
            "test.skip('a', () => {})",
            "test.fixme('a', () => {})",
            "it.skip('a', () => {})",
            "describe.only('a', () => {})",
            "item('a')",
            "",
        ] {
            let lines: Vec<&str> = text.lines().collect();
            assert!(!test_follows(&lines), "{text}");
        }
    }

    #[test]
    fn markers_carry_their_place_and_names() {
        let text = "fn x() {}\n    // req: A-01.1,  B-02.3 ,\n#[test]\nfn t() {}\n// request: no\n";
        assert_eq!(
            markers("tests/x.rs", text),
            [Marker {
                place: "tests/x.rs:2".to_owned(),
                names: vec!["A-01.1".to_owned(), "B-02.3".to_owned()],
                on_test: true,
            }]
        );
    }

    #[test]
    fn rows_ignore_other_lines_and_non_ids() {
        let mut problems = Vec::new();
        let body =
            "text\n| ID | x | y |\n|---|---|---|\n| WI-01.1 | a | test |\n| note | b | test |\n|WI-02|b|later #1|\n";
        let mut rows = Rows::new();
        collect_rows("p.md", body, &mut rows, &mut problems);
        assert_eq!(problems, Vec::<String>::new());
        assert_eq!(
            rows.into_iter().collect::<Vec<_>>(),
            [("WI-01.1", (Scope::Test, "p.md")), ("WI-02", (Scope::Later, "p.md"))]
        );
    }
}
