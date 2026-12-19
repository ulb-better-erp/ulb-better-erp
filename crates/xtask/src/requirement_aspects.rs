//! Every aspect of a requirement is a criterion of its own, and someone
//! checked the split against the requirement's text.
//!
//! Found 2026-12-18 (owner: "wenn die anforderungen verschiedene aspekte
//! haben, sollten das eben auch verschiedene tests prüfen. da brauche ich
//! dich als intelligenz, die das checkt und dann entsprechend mehrere tests
//! einfordert via okf und einem entsprechenden feld / markierung, die man
//! dann deterministisch prüfen kann"): `requirement-tests` proved that each
//! criterion has a test, but nothing proved that the criteria cover every
//! aspect of the text, and nothing noticed when the text changed later.
//!
//! The judgement stays with a reviewer (Claude or a person); this check only
//! makes it visible and keeps it fresh. Each page of type `Requirement`
//! carries `x-ulb-aspects`:
//!
//! * `open`: nobody has split the requirement yet; allowed only while its
//!   acceptance row is a whole row (`gap #n`, `later #n`, `replaced`, `not
//!   product`);
//! * a fingerprint (16 hex digits, [`fingerprint`]): the reviewer checked
//!   that the criteria rows cover every aspect of the text, one criterion
//!   per aspect. The fingerprint covers the text before `## Criteria` and
//!   the ID and wording fingerprint (`requirement_tests::fingerprint`) of
//!   each criterion row, so a change of either makes it stale and the check
//!   asks for a new review. The scope is no part of it.
//!
//! Fails on: a page without the field, `open` on a requirement that has
//! criteria, a fingerprint on one that has none, a stale fingerprint, and a
//! value that is neither.

use std::collections::BTreeMap;

use crate::frontmatter;
use crate::requirement_tests::ledger;
use crate::requirement_trace::is_id;

/// The field on a requirement page.
pub const FIELD: &str = "x-ulb-aspects";

/// Problems of the requirement pages among `okf` against the acceptance
/// pages among `okf`.
#[must_use]
pub fn check(okf: &[(String, String)]) -> Vec<String> {
    let splits = splits(okf);
    let mut problems = Vec::new();
    for (path, text) in okf {
        let Ok(doc) = frontmatter::parse(text) else { continue };
        if doc.fields.get("type").copied() != Some("Requirement") {
            continue;
        }
        let Some(id) = path.rsplit('/').next().and_then(|name| name.strip_suffix(".md")) else {
            continue;
        };
        if !is_id(id) {
            continue;
        }
        let criteria = splits.get(id).map_or(&[][..], Vec::as_slice);
        let now = fingerprint(doc.body, criteria);
        let value = doc.fields.get(FIELD).map(|value| value.trim_matches(['"', '\'']));
        match value {
            None => problems.push(format!(
                "{path}: no {FIELD}; `open` while the acceptance row is whole, `{now}` once a reviewer checked that the criteria cover every aspect of the text"
            )),
            Some("open") if !criteria.is_empty() => problems.push(format!(
                "{path}: {id} is split into criteria; check that they cover every aspect of the text, one criterion each, then set {FIELD}: {now}"
            )),
            Some("open") => {}
            Some(stamp) if is_fingerprint(stamp) => {
                if criteria.is_empty() {
                    problems.push(format!(
                        "{path}: {FIELD} is a review, but {id} has no criteria rows; split it on an acceptance page or set open"
                    ));
                } else if stamp != now {
                    problems.push(format!(
                        "{path}: the text or the criteria of {id} changed since the review ({stamp}, now {now}); check that the criteria still cover every aspect, then set {FIELD}: {now}"
                    ));
                }
            }
            Some(other) => problems.push(format!(
                "{path}: {FIELD} is `{other}`, neither open nor a fingerprint of 16 hex digits"
            )),
        }
    }
    problems
}

/// The fingerprint of a requirement: FNV-1a (64 bit) over its text before
/// `## Criteria` (each line without trailing blanks) and its criteria rows,
/// sorted by ID, as `ID wording-fingerprint` lines.
#[must_use]
pub fn fingerprint(body: &str, criteria: &[(String, String)]) -> String {
    let text = body.split("\n## Criteria").next().unwrap_or(body);
    let mut input: String = text.lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
    input = input.trim().to_owned();
    let mut rows: Vec<String> = criteria.iter().map(|(id, wording)| format!("{id} {wording}")).collect();
    rows.sort();
    for row in rows {
        input.push('\n');
        input.push_str(&row);
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in input.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

fn is_fingerprint(value: &str) -> bool {
    value.len() == 16
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// The criteria rows per requirement ID over all acceptance pages: ID and
/// the fingerprint of its wording.
fn splits(okf: &[(String, String)]) -> BTreeMap<String, Vec<(String, String)>> {
    let mut splits: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for row in ledger(okf) {
        let Some((id, _)) = row.id.split_once('.') else {
            continue;
        };
        splits
            .entry(id.to_owned())
            .or_default()
            .push((row.id.clone(), row.fingerprint));
    }
    splits
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: &str, aspects: Option<&str>, story: &str) -> (String, String) {
        let field = aspects.map_or(String::new(), |value| format!("{FIELD}: {value}\n"));
        (
            format!("okf/requirements/x/{id}.md"),
            format!(
                "---\ntype: Requirement\ntitle: \"{id}\"\n{field}---\n\n# {id}\n\n{story}\n\n## Criteria\n\n- copy\n"
            ),
        )
    }

    fn acceptance(rows: &[&str]) -> (String, String) {
        (
            "okf/requirements/acceptance.md".to_owned(),
            format!(
                "---\ntype: Requirements Acceptance\n---\n\n| ID | Criterion | Release 1 |\n|---|---|---|\n{}\n",
                rows.join("\n")
            ),
        )
    }

    fn stamp_of(story: &str, rows: &[(&str, &str)]) -> String {
        let body = format!("# WI-01\n\n{story}\n\n## Criteria\n\n- copy");
        let criteria: Vec<(String, String)> = rows
            .iter()
            .map(|(id, text)| {
                (
                    (*id).to_owned(),
                    crate::requirement_tests::fingerprint(&[id, text, "test"]),
                )
            })
            .collect();
        fingerprint(&body, &criteria)
    }

    #[test]
    fn open_on_a_whole_row_and_a_fresh_review_on_criteria_pass() {
        let stamp = stamp_of("Story.", &[("WI-01.1", "a"), ("WI-01.2", "b")]);
        let okf = vec![
            page("WI-01", Some(&stamp), "Story."),
            page("WI-02", Some("open"), "Other."),
            acceptance(&[
                "| WI-01.1 | a | test |",
                "| WI-01.2 | b | gap #3 |",
                "| WI-02 | whole | gap #4 |",
            ]),
        ];
        assert_eq!(check(&okf), Vec::<String>::new());
    }

    #[test]
    fn a_new_requirement_without_the_field_fails() {
        let okf = vec![page("WI-03", None, "New."), acceptance(&["| WI-03 | whole | gap #5 |"])];
        let problems = check(&okf);
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("no x-ulb-aspects"), "{problems:?}");
    }

    #[test]
    fn open_after_the_split_and_a_review_without_criteria_fail() {
        let okf = vec![
            page("WI-01", Some("open"), "Story."),
            page("WI-02", Some("0123456789abcdef"), "Other."),
            acceptance(&["| WI-01.1 | a | test |", "| WI-02 | whole | gap #4 |"]),
        ];
        let problems = check(&okf);
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("WI-01 is split into criteria"));
        assert!(problems[1].contains("WI-02 has no criteria rows"));
    }

    #[test]
    fn a_changed_text_a_changed_criterion_or_a_dropped_criterion_make_the_review_stale() {
        let stamp = stamp_of("Story.", &[("WI-01.1", "a"), ("WI-01.2", "b")]);
        for (story, rows) in [
            (
                "Story, now with a second aspect.",
                vec!["| WI-01.1 | a | test |", "| WI-01.2 | b | test |"],
            ),
            (
                "Story.",
                vec!["| WI-01.1 | a, reworded | test |", "| WI-01.2 | b | test |"],
            ),
            ("Story.", vec!["| WI-01.1 | a | test |"]),
        ] {
            let okf = vec![page("WI-01", Some(&stamp), story), acceptance(&rows)];
            let problems = check(&okf);
            assert_eq!(problems.len(), 1, "{story} {rows:?}");
            assert!(problems[0].contains("changed since the review"), "{problems:?}");
        }
        // The scope column is no part of the review: a gap that gets its test keeps it.
        let okf = vec![
            page("WI-01", Some(&stamp), "Story."),
            acceptance(&["| WI-01.1 | a | test |", "| WI-01.2 | b | test |"]),
        ];
        assert_eq!(check(&okf), Vec::<String>::new());
    }

    #[test]
    fn a_value_that_is_neither_fails_and_quotes_are_allowed() {
        let okf = vec![
            page("WI-02", Some("done"), "x"),
            acceptance(&["| WI-02 | whole | gap #4 |"]),
        ];
        assert!(check(&okf)[0].contains("neither open nor a fingerprint"));
        let okf = vec![
            page("WI-02", Some("\"open\""), "x"),
            acceptance(&["| WI-02 | whole | gap #4 |"]),
        ];
        assert_eq!(check(&okf), Vec::<String>::new());
        // Sixteen digits, and only lower-case hex ones.
        for value in ["abc", "zzzzzzzzzzzzzzzz", "0123456789ABCDEF", "0123456789abcdef0"] {
            let okf = vec![
                page("WI-02", Some(value), "x"),
                acceptance(&["| WI-02 | whole | gap #4 |"]),
            ];
            assert!(check(&okf)[0].contains("neither open nor a fingerprint"), "{value}");
        }
    }

    #[test]
    fn only_rows_whose_first_cell_is_a_criterion_count() {
        let okf = vec![
            page("WI-02", Some("open"), "x"),
            acceptance(&[
                "| WI-02.x | junk | gap #1 |",
                "| WI-02. | junk | gap #1 |",
                "| WI-02 | whole | gap #4 |",
            ]),
        ];
        assert_eq!(check(&okf), Vec::<String>::new());
    }

    #[test]
    fn the_fingerprint_is_fnv_1a_of_the_text() {
        // FNV-1a 64 of "a"; pins the function, not only its determinism.
        assert_eq!(fingerprint("a", &[]), "af63dc4c8601ec8c");
        assert_eq!(fingerprint("a\n\n\n## Criteria\n\n- x", &[]), "af63dc4c8601ec8c");
    }

    #[test]
    fn trailing_blanks_and_the_order_of_rows_do_not_change_the_fingerprint() {
        let rows = [
            ("WI-01.2".to_owned(), "b".to_owned()),
            ("WI-01.1".to_owned(), "a".to_owned()),
        ];
        let sorted = [
            ("WI-01.1".to_owned(), "a".to_owned()),
            ("WI-01.2".to_owned(), "b".to_owned()),
        ];
        assert_eq!(
            fingerprint("# T\n\nStory.  \n", &rows),
            fingerprint("# T\n\nStory.", &sorted)
        );
        assert_ne!(
            fingerprint("# T\n\nStory.", &sorted),
            fingerprint("# T\n\nStory!", &sorted)
        );
    }
}
