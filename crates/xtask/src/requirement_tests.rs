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
//! A test names its criterion with a tag (owner 2026-12-18: tags in the
//! test name instead of comment markers): a Playwright title carries
//! `@WI-07.1`, a Rust feature or integration test function ends in
//! `_req_wi_07_1` (with `#[test]`, `#[tokio::test]` or `#[laravel::test]`,
//! without `#[ignore]`). Only end-to-end tests under `e2e/`, feature tests
//! under `tests/` and integration tests under `crates/<crate>/tests/` carry
//! tags; each test carries exactly one. This check reads the sources;
//! `crate::requirement_results` reads the reports of the run, so that only
//! a test that ran green proves its criterion.
//!
//! Fails on: no page, a defined ID without a row, a row of an unknown ID, an
//! ID with both a whole row and criteria, a doubled row (also across pages), an unknown scope, `test`
//! without a test, `gap` or `later` with a test (the row moves to `test`,
//! so the list of gaps only shrinks), a tag that names no criterion, a test
//! with more than one tag, a tagged function that is no test, and a left-over
//! `// req:` comment marker.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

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

/// One tagged test found in a test file.
#[derive(Debug, PartialEq, Eq)]
struct Marker {
    /// `path:line` of the tag.
    place: String,
    /// The criteria it names.
    names: Vec<String>,
    /// Whether it is a test that runs.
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
    problems.extend(tests.iter().flat_map(|(path, text)| stray(path, text)));
    let markers: Vec<Marker> = tests.iter().flat_map(|(path, text)| markers(path, text)).collect();
    let sums: BTreeMap<String, String> = ledger(okf).into_iter().map(|row| (row.id, row.fingerprint)).collect();
    let tested = tested(&markers, &rows, &sums, &mut problems);
    let summary = judge(&rows, &tested, &mut problems);
    (problems, summary)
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
    /// The [`fingerprint`] of the row's wording.
    pub fingerprint: String,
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
                fingerprint: fingerprint(&cells),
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

/// The fingerprint of a row's wording (owner 2026-12-18, like Gherkin: a
/// change of the criterion in okf invalidates its test): four hex digits of
/// the FNV-1a hash of the cells between ID and scope, blanks collapsed. A
/// tag carries it (`@WI-07.1:3f9a`, `_req_wi_07_1_3f9a`); a tag with another
/// one is stale until the test is checked against the new wording.
#[must_use]
pub fn fingerprint(cells: &[&str]) -> String {
    let inner = cells.get(1..cells.len().saturating_sub(1)).unwrap_or_default();
    let text = inner.join(" | ").split_whitespace().collect::<Vec<_>>().join(" ");
    let hash = text.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    });
    format!("{:04x}", (hash ^ (hash >> 16)) & 0xffff)
}

/// The tags of the criteria of `rows`, with their current fingerprints:
/// `WI-07.1 @WI-07.1:3f9a _req_wi_07_1_3f9a`, one line each.
#[must_use]
pub fn tags(rows: &[Row]) -> String {
    rows.iter()
        .filter(|row| row.id.contains('.'))
        .fold(String::new(), |mut out, row| {
            let rust = row.id.to_ascii_lowercase().replace(['-', '.'], "_");
            let _ = writeln!(
                out,
                "{} @{}:{} _req_{rust}_{}",
                row.id, row.id, row.fingerprint, row.fingerprint
            );
            out
        })
}

/// One row of an acceptance page: its scope and the page it stands on.
type Rows<'a> = BTreeMap<&'a str, (Scope, &'a str)>;

/// The criteria named by the tags of tests that run. Each aspect of a
/// requirement is proven on its own (owner 2026-12-18), so a test carries
/// exactly one tag; a test with several proves none of them.
fn tested<'a>(
    markers: &'a [Marker],
    rows: &Rows<'_>,
    sums: &BTreeMap<String, String>,
    problems: &mut Vec<String>,
) -> BTreeSet<&'a str> {
    let mut tested = BTreeSet::new();
    for marker in markers {
        if !marker.on_test {
            problems.push(format!("{}: the tagged function is no test that runs", marker.place));
        }
        if marker.names.len() > 1 {
            problems.push(format!(
                "{}: a test carries exactly one requirement tag, this one {}",
                marker.place,
                marker.names.join(", ")
            ));
        }
        for name in &marker.names {
            let (criterion, sum) = name.split_once(':').unwrap_or((name, ""));
            let current = sums.get(criterion).map_or("", String::as_str);
            if !rows.contains_key(criterion) {
                problems.push(format!(
                    "{}: {criterion} is no criterion of an acceptance page",
                    marker.place
                ));
            } else if sum != current {
                problems.push(format!(
                    "{}: the tag of {criterion} carries {}, its wording now has `{current}`: \
                     check the test against the criterion, then tag it @{criterion}:{current} or _req_{}_{current}",
                    marker.place,
                    if sum.is_empty() {
                        "no fingerprint".to_owned()
                    } else {
                        format!("the fingerprint `{sum}`")
                    },
                    criterion.to_ascii_lowercase().replace(['-', '.'], "_")
                ));
            } else if marker.on_test && marker.names.len() == 1 {
                tested.insert(criterion);
            }
        }
    }
    tested
}

/// Compares each row's scope with its tests and counts the rows.
/// A `gap` or `later` row moves to `test` once a test names it.
fn judge(rows: &Rows<'_>, tested: &BTreeSet<&str>, problems: &mut Vec<String>) -> Summary {
    let mut summary = Summary::default();
    for (id, (scope, page)) in rows {
        let has_test = tested.contains(id);
        match scope {
            Scope::Test if !has_test => problems.push(format!("{page}: {id} is marked test, but no test names it")),
            Scope::Gap | Scope::Later if has_test => {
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

/// Whether a path holds tests that prove a criterion (owner 2026-12-18: "das
/// wären e2e tests oder? das sind keine unit tests"): a Playwright test under
/// `e2e/`, a feature test under `tests/` that drives the whole application
/// through its doors (HTTP, MCP, console), or a crate's integration test
/// under `crates/<crate>/tests/`. Unit tests carry no tags.
fn proving(path: &str) -> Option<Kind> {
    let crate_tests = path
        .strip_prefix("crates/")
        .and_then(|rest| rest.split_once("/tests/"))
        .is_some_and(|(krate, _)| !krate.split('/').any(|part| part == "src"));
    #[expect(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "the convention is lower-case extensions"
    )]
    if path.starts_with("e2e/") && path.ends_with(".ts") {
        Some(Kind::Playwright)
    } else if (path.starts_with("tests/") || crate_tests) && path.ends_with(".rs") {
        Some(Kind::Rust)
    } else {
        None
    }
}

/// The two kinds of proving tests and how each carries its tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `test('title @WI-07.1', ...)`: a Playwright tag in the title.
    Playwright,
    /// `fn title_req_wi_07_1()`: the criterion as the suffix of the name.
    Rust,
}

/// The tags of the tests of one file (owner 2026-12-18: tags in the test
/// name instead of comment markers). A Playwright tag `@WI-07.1` anywhere in
/// a string of an e2e file; a Rust test function whose name ends in
/// `_req_wi_07_1` (with `#[test]`, `#[tokio::test]` or `#[laravel::test]`,
/// without `#[ignore]`). Whether the test ran green is decided from the
/// reports of the run (`crate::requirement_results`).
fn markers(path: &str, text: &str) -> Vec<Marker> {
    let lines: Vec<&str> = text.lines().collect();
    let place = |index: usize| format!("{path}:{}", index + 1);
    match proving(path) {
        Some(Kind::Playwright) => lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let names = script_tags(line);
                (!names.is_empty()).then(|| Marker {
                    place: place(index),
                    names,
                    on_test: true,
                })
            })
            .collect(),
        Some(Kind::Rust) => lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let name = function_name(line)?;
                let criterion = rust_tag(name)?;
                Some(Marker {
                    place: place(index),
                    names: vec![criterion],
                    on_test: test_above(&lines[..index]),
                })
            })
            .collect(),
        None => Vec::new(),
    }
}

/// Tags where they prove nothing: a left-over `// req:` comment marker in
/// any file, and a tagged unit test (a Rust function outside the proving
/// paths, a Vitest title), whose green run the reports would count.
#[expect(
    clippy::case_sensitive_file_extension_comparisons,
    reason = "the convention is lower-case extensions"
)]
fn stray(path: &str, text: &str) -> Vec<String> {
    let unit = proving(path).is_none();
    text.lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let place = format!("{path}:{}", index + 1);
            if line.trim().starts_with("// req:") {
                Some(format!(
                    "{place}: `// req:` markers are replaced by tags: `@WI-07.1` in a Playwright title, \
                     `fn name_req_wi_07_1` for a Rust feature test (okf/requirements/acceptance.md)"
                ))
            } else if unit
                && (path.ends_with(".rs") && function_name(line).and_then(rust_tag).is_some()
                    || path.ends_with(".ts") && !script_tags(line).is_empty())
            {
                Some(format!(
                    "{place}: a unit test carries no requirement tag; tag an end-to-end, feature or integration test"
                ))
            } else {
                None
            }
        })
        .collect()
}

/// The Playwright tags `@WI-07.1:3f9a` of a line, with their fingerprint
/// if they carry one (`WI-07.1:3f9a`, else `WI-07.1`).
#[must_use]
pub fn script_tags(line: &str) -> Vec<String> {
    line.split('@')
        .skip(1)
        .filter_map(|rest| {
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':')))
                .unwrap_or(rest.len());
            let tag = rest[..end].trim_end_matches(['.', ':']);
            let (criterion, sum) = tag
                .split_once(':')
                .map_or((tag, None), |(criterion, sum)| (criterion, Some(sum)));
            let (id, n) = criterion.split_once('.')?;
            (is_id(id) && is_number(n) && sum.is_none_or(is_sum)).then(|| tag.to_owned())
        })
        .collect()
}

/// The criterion a Rust test name ends in, with its fingerprint if it
/// carries one: `title_req_wi_07_1_3f9a` is `WI-07.1:3f9a`, `title_req_wi_07_1`
/// is `WI-07.1`.
#[must_use]
pub fn rust_tag(name: &str) -> Option<String> {
    let (_, tag) = name.rsplit_once("_req_")?;
    let mut parts = tag.split('_');
    let (letters, number, n) = (parts.next()?, parts.next()?, parts.next()?);
    let sum = parts.next();
    let id = format!("{}-{number}", letters.to_ascii_uppercase());
    let lower = letters.bytes().all(|byte| byte.is_ascii_lowercase());
    (parts.next().is_none() && lower && is_id(&id) && is_number(n) && sum.is_none_or(is_sum))
        .then(|| sum.map_or_else(|| format!("{id}.{n}"), |sum| format!("{id}.{n}:{sum}")))
}

/// Whether `n` is the number of a criterion.
fn is_number(n: &str) -> bool {
    !n.is_empty() && n.bytes().all(|byte| byte.is_ascii_digit())
}

/// Whether `sum` is a [`fingerprint`]: four lower-case hex digits.
fn is_sum(sum: &str) -> bool {
    sum.len() == 4 && sum.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// The name of the function a line declares, if any.
fn function_name(line: &str) -> Option<&str> {
    let line = line.trim();
    let rest = ["fn ", "async fn ", "pub fn ", "pub async fn "]
        .iter()
        .find_map(|start| line.strip_prefix(start))?;
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    Some(&rest[..end])
}

/// Whether the attributes directly above a function make it a test that
/// runs: `#[test]`, `#[tokio::test]` or `#[laravel::test]`, no `#[ignore]`.
fn test_above(lines: &[&str]) -> bool {
    let mut test = false;
    for line in lines.iter().rev().map(|line| line.trim()) {
        if line.is_empty() || line.starts_with("//") {
            continue;
        }
        if !line.starts_with("#[") {
            break;
        }
        if line.starts_with("#[ignore") {
            return false;
        }
        test |= ["#[test]", "#[tokio::test", "#[laravel::test"]
            .iter()
            .any(|attribute| line.starts_with(attribute));
    }
    test
}

#[cfg(test)]
mod tests {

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

    /// A Rust feature test tagged with the criterion `tag` (`wi_01_1`).
    fn rust_test(tag: &str) -> String {
        format!("#[laravel::test]\nasync fn works_req_{tag}(app: App) {{}}\n")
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
        let tests = vec![file("tests/a.rs", &rust_test("wi_01_1_db43"))];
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
            file("e2e/tests/a.spec.ts", "test('x @WI-01.2:cae9', async () => {});\n"),
            file("e2e/tests/b.spec.ts", "test('y @WI-01.3:ca5e', async () => {});\n"),
            // A test with two tags proves neither (each aspect its own test).
            file(
                "e2e/tests/c.spec.ts",
                "test('z @WI-01.1:cd20 @WI-01.2:cae9', async () => {});\n",
            ),
        ];
        assert_eq!(
            run(&okf, &tests),
            [
                "e2e/tests/c.spec.ts:1: a test carries exactly one requirement tag, this one WI-01.1:cd20, WI-01.2:cae9",
                "okf/requirements/acceptance.md: WI-01.1 is marked test, but no test names it",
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
    fn a_tag_must_name_a_criterion_and_stand_on_a_test() {
        let okf = vec![source(&["WI-01"]), acceptance(&["| WI-01.1 | a | test |"])];
        let tests = vec![
            file("tests/a.rs", &rust_test("wi_01_1_cd20")),
            file("tests/b.rs", &rust_test("wi_01_2_cd20")),
            file(
                "e2e/tests/b.spec.ts",
                "test('x @WI-01', () => {});\ntest('y @WI-01.2:cd20', () => {});\n",
            ),
            file("tests/d.rs", "#[test]\n#[ignore]\nfn skipped_req_wi_01_1_cd20() {}\n"),
        ];
        assert_eq!(
            run(&okf, &tests),
            [
                "tests/b.rs:2: WI-01.2 is no criterion of an acceptance page",
                "e2e/tests/b.spec.ts:2: WI-01.2 is no criterion of an acceptance page",
                "tests/d.rs:3: the tagged function is no test that runs",
            ]
        );
    }

    #[test]
    fn a_tagged_helper_does_not_count_as_a_test() {
        let okf = vec![source(&["WI-01"]), acceptance(&["| WI-01.1 | a | test |"])];
        let tests = vec![file("tests/c.rs", "fn helper_req_wi_01_1_cd20() {}\n")];
        assert_eq!(
            run(&okf, &tests),
            [
                "tests/c.rs:1: the tagged function is no test that runs",
                "okf/requirements/acceptance.md: WI-01.1 is marked test, but no test names it",
            ]
        );
    }

    #[test]
    #[expect(
        clippy::case_sensitive_file_extension_comparisons,
        reason = "the convention is lower-case extensions"
    )]
    fn unit_tests_and_sources_carry_no_tags() {
        let okf = vec![source(&["WI-01"]), acceptance(&["| WI-01.1 | a | test |"])];
        let missing = "okf/requirements/acceptance.md: WI-01.1 is marked test, but no test names it";
        let stray = |path: &str, line: usize| {
            format!(
                "{path}:{line}: a unit test carries no requirement tag; tag an end-to-end, feature or integration test"
            )
        };
        for path in ["crates/core/src/a_tests.rs", "crates/core/src/tests/a.rs", "src/a.rs"] {
            let tests = vec![file(
                path,
                &format!("// test('x @WI-01.1:cd20');\n{}", rust_test("wi_01_1_cd20")),
            )];
            assert_eq!(run(&okf, &tests), [stray(path, 3), missing.to_owned()], "{path}");
        }
        for path in [
            "resources/js/a.test.ts",
            "resources/js/a.test.tsx",
            "e2e/tests/a.spec.js",
        ] {
            let tests = vec![file(path, "test('x @WI-01.1:cd20');\nfn a_req_wi_01_1_cd20() {}\n")];
            let expected: Vec<String> = path
                .ends_with(".ts")
                .then(|| stray(path, 1))
                .into_iter()
                .chain([missing.to_owned()])
                .collect();
            assert_eq!(run(&okf, &tests), expected, "{path}");
        }
        for path in [
            "crates/core/tests/a.rs",
            "crates/bundles/x/tests/a.rs",
            "tests/a.rs",
            "e2e/a.ts",
        ] {
            let tests = vec![file(
                path,
                &format!("// test('x @WI-01.1:cd20');\n{}", rust_test("wi_01_1_cd20")),
            )];
            assert_eq!(run(&okf, &tests), Vec::<String>::new(), "{path}");
        }
    }

    #[test]
    fn a_changed_wording_makes_the_tags_of_its_criterion_stale() {
        let okf = vec![source(&["WI-01"]), acceptance(&["| WI-01.1 | a | test |"])];
        let stale = |place: &str, carries: &str| {
            format!(
                "{place}: the tag of WI-01.1 carries {carries}, its wording now has `cd20`: check the test against \
                 the criterion, then tag it @WI-01.1:cd20 or _req_wi_01_1_cd20"
            )
        };
        let missing = "okf/requirements/acceptance.md: WI-01.1 is marked test, but no test names it";
        for (tests, carries) in [
            (file("tests/a.rs", &rust_test("wi_01_1_cae9")), "the fingerprint `cae9`"),
            (file("tests/a.rs", &rust_test("wi_01_1")), "no fingerprint"),
        ] {
            assert_eq!(
                run(&okf, &[tests]),
                [stale("tests/a.rs:2", carries), missing.to_owned()]
            );
        }
        let tests = vec![file("e2e/a.ts", "test('x @WI-01.1:cae9', f);\n")];
        assert_eq!(
            run(&okf, &tests),
            [stale("e2e/a.ts:1", "the fingerprint `cae9`"), missing.to_owned()]
        );
    }

    #[test]
    fn the_fingerprint_reads_the_wording_between_id_and_scope_only() {
        assert_eq!(fingerprint(&["WI-01.1", "a", "test"]), "cd20");
        assert_eq!(fingerprint(&["WI-02.7", " a ", "gap #3"]), "cd20");
        assert_eq!(fingerprint(&["WI-01.1", "a  b", "test"]), fingerprint(&["", "a b", ""]));
        assert_eq!(fingerprint(&["", "a", "b", ""]), fingerprint(&["", "a | b", ""]));
        assert_ne!(fingerprint(&["WI-01.1", "A", "test"]), "cd20");
        assert_eq!(fingerprint(&["WI-01.1", "test"]), fingerprint(&[]));
        assert_eq!(
            tags(&ledger(&[acceptance(&[
                "| WI-01 | whole | gap #1 |",
                "| WI-02.1 | a | test |"
            ])])),
            "WI-02.1 @WI-02.1:cd20 _req_wi_02_1_cd20\n"
        );
    }

    #[test]
    fn left_over_comment_markers_fail_in_every_file() {
        let okf = vec![source(&["WI-01"]), acceptance(&["| WI-01.1 | a | gap #1 |"])];
        let tests = vec![file("resources/js/a.test.ts", "x\n  // req: WI-01.1\n// request\n")];
        assert_eq!(
            run(&okf, &tests),
            [
                "resources/js/a.test.ts:2: `// req:` markers are replaced by tags: `@WI-07.1` in a Playwright title, \
              `fn name_req_wi_07_1` for a Rust feature test (okf/requirements/acceptance.md)"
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
        let tests = vec![file("tests/a.rs", &rust_test("wi_02_1_836d"))];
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
    fn only_test_attributes_directly_above_make_a_test() {
        for text in [
            "#[test]",
            "#[tokio::test]",
            "\n// why\n#[laravel::test(app = with_gitlab)]\n#[expect(x)]",
            "#[laravel::test]\n\n",
        ] {
            let lines: Vec<&str> = text.lines().collect();
            assert!(test_above(&lines), "{text}");
        }
        for text in [
            "",
            "#[expect(x)]",
            "#[test]\n#[ignore = \"slow\"]",
            "#[ignore]\n#[test]",
            "#[test]\nfn other() {}\n",
            "#[testing]",
        ] {
            let lines: Vec<&str> = text.lines().collect();
            assert!(!test_above(&lines), "{text}");
        }
    }

    #[test]
    fn tags_are_read_from_titles_and_function_names() {
        assert_eq!(
            script_tags("test('a @WI-07.1, then @UX-05.12.', @x @AB-1.2 @WI-07 @WI-07.x mail@WI-01.3"),
            ["WI-07.1", "UX-05.12", "WI-01.3"]
        );
        assert_eq!(script_tags("test('a', () => {})"), Vec::<String>::new());
        assert_eq!(
            script_tags("@WI-07.1:3f9a. @WI-07.2:3F9A @WI-07.3:3f9 @WI-07.4:: @WI-07.5:3f9ab"),
            ["WI-07.1:3f9a", "WI-07.4"]
        );
        assert_eq!(rust_tag("creates_req_wi_07_1").as_deref(), Some("WI-07.1"));
        assert_eq!(rust_tag("creates_req_wi_07_1_3f9a").as_deref(), Some("WI-07.1:3f9a"));
        assert_eq!(rust_tag("creates_req_wi_07_1_0000").as_deref(), Some("WI-07.1:0000"));
        assert_eq!(rust_tag("a__b_req_str_08_12").as_deref(), Some("STR-08.12"));
        for name in [
            "creates_wi_07_1",
            "creates_req_wi_07",
            "creates_req_wi_07_",
            "creates_req_wi_07_1_2",
            "creates_req_wi_07_1_3f9g",
            "creates_req_wi_07_1_3f9a_1",
            "creates_req_Wi_07_1",
            "creates_req_wi_7_1",
            "creates_req_wi_07_x",
        ] {
            assert_eq!(rust_tag(name), None, "{name}");
        }
    }

    #[test]
    fn function_names_are_read_from_declarations() {
        assert_eq!(function_name("    pub async fn a_b1(app: App) {"), Some("a_b1"));
        assert_eq!(function_name("fn a() {}"), Some("a"));
        assert_eq!(function_name("pub fn a<T>() {}"), Some("a"));
        assert_eq!(function_name("let fn_x = 1;"), None);
        assert_eq!(function_name("fn"), None);
    }

    #[test]
    fn markers_carry_their_place_and_names() {
        let text = "fn x() {}\n#[test]\nfn t_req_ab_01_1() {}\n";
        assert_eq!(
            markers("tests/x.rs", text),
            [Marker {
                place: "tests/x.rs:3".to_owned(),
                names: vec!["AB-01.1".to_owned()],
                on_test: true,
            }]
        );
        assert_eq!(
            markers(
                "e2e/x.spec.ts",
                "test.describe('x', () => {\n  test('y @AB-01.1 @BC-02.3', f);\n"
            ),
            [Marker {
                place: "e2e/x.spec.ts:2".to_owned(),
                names: vec!["AB-01.1".to_owned(), "BC-02.3".to_owned()],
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
