//! Every requirement ID of the OKF is traced (`okf/requirements/trace.md`).
//!
//! A requirement is defined by a heading `### ID ...` on a page of type
//! `Requirements Source`, or by the first cell of a table row on a page of
//! type `Requirements`. The one page of type `Requirements Trace` holds one
//! row per defined ID; its last cell names at least one issue (`#n`) or links
//! an OKF page. A missing, doubled or unknown ID, a row without a target and
//! a link to a page that does not exist all fail.

use std::collections::{BTreeMap, BTreeSet};

use crate::frontmatter;

/// Problems of the requirement trace in `files` (path and text of every
/// tracked file below `okf/`).
#[must_use]
pub fn check(files: &[(String, String)]) -> Vec<String> {
    let pages: BTreeSet<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
    let mut defined: BTreeMap<String, String> = BTreeMap::new();
    let mut problems = Vec::new();
    let mut traces = Vec::new();
    for (path, text) in files {
        let Ok(doc) = frontmatter::parse(text) else { continue };
        match doc.fields.get("type").copied() {
            Some("Requirements Source") => define(&mut defined, &mut problems, path, headings(doc.body)),
            Some("Requirements") => define(&mut defined, &mut problems, path, table_ids(doc.body)),
            Some("Requirements Trace") => traces.push((path, doc.body)),
            _ => {}
        }
    }
    let [(trace_path, body)] = traces.as_slice() else {
        problems.push(format!(
            "okf: {} pages of type Requirements Trace, expected exactly one",
            traces.len()
        ));
        return problems;
    };
    let mut seen = BTreeSet::new();
    for row in body.lines().filter_map(trace_row) {
        let (id, target) = row;
        if !seen.insert(id) {
            problems.push(format!("{trace_path}: {id} has more than one row"));
        }
        if !defined.contains_key(id) {
            problems.push(format!("{trace_path}: {id} is defined on no requirements page"));
        }
        problems.extend(check_target(trace_path, id, target, &pages));
    }
    for (id, path) in &defined {
        if !seen.contains(id.as_str()) {
            problems.push(format!("{trace_path}: no row for {id} (defined in {path})"));
        }
    }
    problems
}

/// The requirement IDs that the pages of `files` define (see the module
/// documentation), without the problems of doubled definitions.
#[must_use]
pub fn defined_ids(files: &[(String, String)]) -> BTreeSet<String> {
    files
        .iter()
        .filter_map(|(_, text)| frontmatter::parse(text).ok())
        .flat_map(|doc| match doc.fields.get("type").copied() {
            Some("Requirements Source") => headings(doc.body),
            Some("Requirements") => table_ids(doc.body),
            _ => Vec::new(),
        })
        .map(str::to_owned)
        .collect()
}

/// Records `ids` as defined on `path`; an ID defined twice is a problem.
fn define(defined: &mut BTreeMap<String, String>, problems: &mut Vec<String>, path: &str, ids: Vec<&str>) {
    for id in ids {
        if let Some(first) = defined.insert(id.to_owned(), path.to_owned()) {
            problems.push(format!("{path}: {id} is already defined in {first}"));
        }
    }
}

/// The IDs of the headings `### ID title`.
fn headings(body: &str) -> Vec<&str> {
    body.lines()
        .filter_map(|line| line.strip_prefix("### "))
        .filter_map(|rest| rest.split_whitespace().next())
        .filter(|word| is_id(word))
        .collect()
}

/// The IDs in the first cell of table rows.
fn table_ids(body: &str) -> Vec<&str> {
    body.lines().filter_map(first_cell).filter(|cell| is_id(cell)).collect()
}

/// The trimmed first cell of a table row.
fn first_cell(line: &str) -> Option<&str> {
    line.strip_prefix('|')?.split('|').next().map(str::trim)
}

/// ID and last cell of a trace row whose first cell is an ID.
fn trace_row(line: &str) -> Option<(&str, &str)> {
    let id = first_cell(line).filter(|cell| is_id(cell))?;
    let cells: Vec<&str> = line.trim().trim_end_matches('|').split('|').collect();
    Some((id, cells.last().map_or("", |cell| cell.trim())))
}

/// `AB-12` to `ABCD-12`: two to four capital letters, a dash, two digits.
pub fn is_id(word: &str) -> bool {
    let Some((letters, digits)) = word.split_once('-') else {
        return false;
    };
    (2..=4).contains(&letters.len())
        && letters.bytes().all(|byte| byte.is_ascii_uppercase())
        && digits.len() == 2
        && digits.bytes().all(|byte| byte.is_ascii_digit())
}

/// A target names an issue or links a page; every linked page exists.
fn check_target(path: &str, id: &str, target: &str, pages: &BTreeSet<&str>) -> Vec<String> {
    let links = links(target);
    let mut problems: Vec<String> = links
        .iter()
        .filter(|link| !pages.contains(format!("okf{link}").as_str()))
        .map(|link| format!("{path}: {id} links ({link}), which is no OKF page"))
        .collect();
    if links.is_empty() && !names_issue(target) {
        problems.push(format!("{path}: {id} names no issue (#n) and links no OKF page"));
    }
    problems
}

/// The OKF links `](/path.md)` of `text`, without an anchor.
fn links(text: &str) -> Vec<&str> {
    text.split("](")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .map(|link| link.split('#').next().unwrap_or(link))
        .filter(|link| link.starts_with('/'))
        .collect()
}

/// `#` followed by a digit.
fn names_issue(text: &str) -> bool {
    text.split('#')
        .skip(1)
        .any(|rest| rest.starts_with(|c: char| c.is_ascii_digit()))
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

    fn table(path: &str, ids: &[&str]) -> (String, String) {
        let rows = ids.iter().fold(String::new(), |mut rows, id| {
            let _ = writeln!(rows, "| {id} | Text | [E] |");
            rows
        });
        file(
            path,
            &format!("---\ntype: Requirements\n---\n\n| ID | Requirement | Marker |\n|---|---|---|\n{rows}"),
        )
    }

    fn trace(rows: &[&str]) -> (String, String) {
        file(
            "okf/requirements/trace.md",
            &format!(
                "---\ntype: Requirements Trace\n---\n\n| ID | Requirement | Traced to |\n|---|---|---|\n{}\n",
                rows.join("\n")
            ),
        )
    }

    #[test]
    fn every_defined_id_with_an_issue_or_a_page_passes() {
        let files = vec![
            source(&["GRD-01", "VOR-01"]),
            table("okf/requirements/erp.md", &["ERP-01"]),
            file("okf/open-points.md", "---\ntype: x\n---\n"),
            trace(&[
                "| GRD-01 | Titel | #17, #18 |",
                "| VOR-01 | Titel | [open points](/open-points.md#a): not product |",
                "| ERP-01 | [ERP](/requirements/erp.md) | #57 |",
            ]),
        ];
        assert_eq!(check(&files), Vec::<String>::new());
    }

    #[test]
    fn a_defined_id_without_a_row_fails() {
        let files = vec![source(&["GRD-01", "GRD-02"]), trace(&["| GRD-01 | T | #1 |"])];
        assert_eq!(
            check(&files),
            ["okf/requirements/trace.md: no row for GRD-02 (defined in okf/requirements/source.md)"]
        );
    }

    #[test]
    fn an_id_of_a_requirements_table_without_a_row_fails() {
        let files = vec![table("okf/requirements/bi.md", &["BI-01"]), trace(&[])];
        assert_eq!(
            check(&files),
            ["okf/requirements/trace.md: no row for BI-01 (defined in okf/requirements/bi.md)"]
        );
    }

    #[test]
    fn an_unknown_or_doubled_row_fails() {
        let files = vec![
            source(&["GRD-01"]),
            trace(&["| GRD-01 | T | #1 |", "| GRD-01 | T | #2 |", "| XYZ-99 | T | #3 |"]),
        ];
        assert_eq!(
            check(&files),
            [
                "okf/requirements/trace.md: GRD-01 has more than one row",
                "okf/requirements/trace.md: XYZ-99 is defined on no requirements page",
            ]
        );
    }

    #[test]
    fn a_row_without_target_or_with_a_missing_page_fails() {
        let files = vec![
            source(&["GRD-01", "GRD-02", "GRD-03"]),
            trace(&[
                "| GRD-01 | T | later |",
                "| GRD-02 | T | [gone](/gone.md) |",
                "| GRD-03 | T | # 4 |",
            ]),
        ];
        assert_eq!(
            check(&files),
            [
                "okf/requirements/trace.md: GRD-01 names no issue (#n) and links no OKF page",
                "okf/requirements/trace.md: GRD-02 links (/gone.md), which is no OKF page",
                "okf/requirements/trace.md: GRD-03 names no issue (#n) and links no OKF page",
            ]
        );
    }

    #[test]
    fn an_id_defined_on_two_pages_fails() {
        let files = vec![
            source(&["GRD-01"]),
            table("okf/requirements/b.md", &["GRD-01"]),
            trace(&["| GRD-01 | T | #1 |"]),
        ];
        assert_eq!(
            check(&files),
            ["okf/requirements/b.md: GRD-01 is already defined in okf/requirements/source.md"]
        );
    }

    #[test]
    fn no_or_two_trace_pages_fail() {
        assert_eq!(
            check(&[source(&["GRD-01"])]),
            ["okf: 0 pages of type Requirements Trace, expected exactly one"]
        );
        let two = vec![trace(&[]), file("okf/b.md", "---\ntype: Requirements Trace\n---\n")];
        assert_eq!(
            check(&two),
            ["okf: 2 pages of type Requirements Trace, expected exactly one"]
        );
    }

    #[test]
    fn defined_ids_come_from_source_headings_and_requirement_tables_only() {
        let files = vec![
            source(&["GRD-01", "VOR-01"]),
            table("okf/requirements/erp.md", &["ERP-01"]),
            file(
                "okf/requirements/other.md",
                "---\ntype: Decision\n---\n\n| ANF-06 | x |\n### GRD-09 y\n",
            ),
            file("okf/raw.md", "### GRD-08 no front matter\n"),
        ];
        let ids: Vec<String> = defined_ids(&files).into_iter().collect();
        assert_eq!(ids, ["ERP-01", "GRD-01", "VOR-01"]);
    }

    #[test]
    fn only_well_formed_ids_count() {
        for word in ["GR-01", "GRDX-01", "GRD-01"] {
            assert!(is_id(word), "{word}");
        }
        for word in [
            "G-01", "GRDXY-01", "grd-01", "GRD-1", "GRD-001", "GRD-0a", "GRD01", "ID", "Q1",
        ] {
            assert!(!is_id(word), "{word}");
        }
    }

    #[test]
    fn headings_need_three_hashes_and_an_id_first() {
        let body = "## GRD-01 no\n### GRD-02 yes\n### Text GRD-03\n#### GRD-04 no\n";
        assert_eq!(headings(body), ["GRD-02"]);
    }

    #[test]
    fn other_page_types_and_pages_without_front_matter_define_nothing() {
        let files = vec![
            file(
                "okf/requirements/slice.md",
                "---\ntype: Decision\n---\n\n| ANF-06 | x |\n",
            ),
            file("okf/requirements/raw.md", "### GRD-09 no front matter\n"),
            trace(&[]),
        ];
        assert_eq!(check(&files), Vec::<String>::new());
    }

    #[test]
    fn links_keep_only_okf_paths_without_anchor() {
        assert_eq!(
            links("[a](/x.md#q2) and [b](https://e.org) [c](/y/z.md)"),
            ["/x.md", "/y/z.md"]
        );
        assert!(names_issue("see #12"));
        assert!(!names_issue("see # 12 or #x"));
    }
}
