//! How much of the release is proven by tests, and which gaps fell through.
//!
//! Found 2026-12-18 (owner: "das System sollte OKR unterstützen ... ich
//! hatte das Gefühl, dass das jetzt runtergefallen ist. Kannst du prüfen,
//! dass alle Anforderungen via Tests kontrolliert werden bzw. es eine
//! Metrik gibt, die du via Tooling aufrufen kannst?"): the OKR code of #98
//! and #99 was merged, but its criteria stayed `gap` rows without a test,
//! because a code pull request could not change the acceptance page
//! (`pr_rules`), and nothing reported that the built issue still had gaps.
//!
//! Reads the rows of [`crate::requirement_tests::ledger`] and
//!
//! * fails a `gap #n` or `later #n` row whose issue is closed: the issue
//!   closes at acceptance, so its criteria are tested or name the open
//!   issue that builds them;
//! * fails a whole requirement that is still one `gap #n` row although
//!   issue `#n` already has a squash-merged pull request on main (subject
//!   `... (#n) (#pr)`): building it splits it into its aspects;
//! * warns about a `gap #n` criterion of such an issue: built, but no test
//!   names the criterion yet;
//! * reports the coverage: criteria and requirement IDs of the release
//!   that tests prove, per requirement group (`WI`, `STR`, ...).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::requirement_tests::Row;

/// Problems: gap and later rows naming a closed issue.
#[must_use]
pub fn closed_gaps(rows: &[Row], closed: &BTreeSet<u64>) -> Vec<String> {
    rows.iter()
        .filter_map(|row| {
            let issue = row.issue.filter(|issue| closed.contains(issue))?;
            Some(format!(
                "{}: {} names the closed issue #{issue}: add the test that names it, or name the open issue that builds it",
                row.page, row.id
            ))
        })
        .collect()
}

/// Issue numbers of the squash merges among the commit subjects `log` (one
/// per line, `git log --format=%s`): `title (#issue) (#pr)`. Documentation
/// merges (`okf: ...`) build nothing.
#[must_use]
pub fn built_issues(log: &str) -> BTreeSet<u64> {
    log.lines()
        .filter(|subject| !subject.starts_with("okf"))
        .filter_map(|subject| {
            let rest = subject.trim_end().strip_suffix(')')?;
            let (rest, pr) = rest.rsplit_once("(#")?;
            pr.parse::<u64>().ok()?;
            let rest = rest.trim_end().strip_suffix(')')?;
            let (_, issue) = rest.rsplit_once("(#")?;
            issue.parse().ok()
        })
        .collect()
}

/// Problems: a whole requirement still one `gap #n` row although issue
/// `#n` has merged code. Building a requirement splits it into its aspects
/// (criteria), so each aspect can name its own test; the aspects not built
/// yet stay `gap` criteria.
#[must_use]
pub fn unsplit_built(rows: &[Row], built: &BTreeSet<u64>) -> Vec<String> {
    rows.iter()
        .filter(|row| row.in_release && !row.id.contains('.'))
        .filter_map(|row| {
            let issue = row.issue.filter(|issue| built.contains(issue))?;
            Some(format!(
                "{}: {} is one gap row, but #{issue} has merged code: split it into its criteria ({}.1, {}.2, ...), \
                 each aspect its own row",
                row.page, row.id, row.id, row.id
            ))
        })
        .collect()
}

/// Warnings: gap criteria of an issue that has merged code.
#[must_use]
pub fn built_gaps(rows: &[Row], built: &BTreeSet<u64>) -> Vec<String> {
    let mut by_issue: BTreeMap<u64, Vec<&str>> = BTreeMap::new();
    // Only `gap` and `later` rows name an issue; `later` is not in the release.
    for row in rows.iter().filter(|row| row.in_release && row.id.contains('.')) {
        if let Some(issue) = row.issue.filter(|issue| built.contains(issue)) {
            by_issue.entry(issue).or_default().push(&row.id);
        }
    }
    by_issue
        .into_iter()
        .map(|(issue, ids)| {
            format!(
                "#{issue} has merged code, but no test names {}: tag its tests and flip the rows",
                ids.join(", ")
            )
        })
        .collect()
}

/// Counts of one requirement group or of the whole release.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Counts {
    /// Criteria rows (and whole-requirement gap rows) in the release.
    pub criteria: usize,
    /// Of those, marked `test`.
    pub tested: usize,
    /// Requirement IDs in the release.
    pub ids: usize,
    /// IDs whose every row is `test`.
    pub ids_tested: usize,
    /// IDs with `test` and `gap` rows.
    pub ids_partly: usize,
    /// IDs that are still one whole `gap` row, not split into criteria.
    pub ids_unsplit: usize,
}

impl Counts {
    /// Tested criteria in per mille, 0 for none (an integer, so the report
    /// is the same on every machine).
    #[must_use]
    pub fn per_mille(self) -> usize {
        (self.tested * 1000).checked_div(self.criteria).unwrap_or(0)
    }
}

/// The counts per group (the letters of the ID) and for the whole release.
#[must_use]
pub fn coverage(rows: &[Row]) -> (BTreeMap<String, Counts>, Counts) {
    let mut ids: BTreeMap<&str, (usize, usize, bool)> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.in_release) {
        let (id, whole) = row
            .id
            .split_once('.')
            .map_or((row.id.as_str(), true), |(id, _)| (id, false));
        let entry = ids.entry(id).or_default();
        entry.0 += 1;
        entry.1 += usize::from(row.marked_test);
        entry.2 |= whole;
    }
    let mut groups: BTreeMap<String, Counts> = BTreeMap::new();
    let mut total = Counts::default();
    for (id, (rows, tested, whole)) in ids {
        let group = id.split_once('-').map_or(id, |(letters, _)| letters);
        for counts in [groups.entry(group.to_owned()).or_default(), &mut total] {
            counts.criteria += rows;
            counts.tested += tested;
            counts.ids += 1;
            counts.ids_tested += usize::from(tested == rows);
            counts.ids_partly += usize::from(tested > 0 && tested < rows);
            counts.ids_unsplit += usize::from(whole);
        }
    }
    (groups, total)
}

/// One line of the report: tested criteria and IDs.
fn line(name: &str, counts: Counts) -> String {
    let mille = counts.per_mille();
    format!(
        "{name:<8} {:>4}/{:<4} criteria tested ({:>3}.{} %)  IDs: {} tested, {} partly, {} untested ({} not split) of {}\n",
        counts.tested,
        counts.criteria,
        mille / 10,
        mille % 10,
        counts.ids_tested,
        counts.ids_partly,
        counts.ids - counts.ids_tested - counts.ids_partly,
        counts.ids_unsplit,
        counts.ids
    )
}

/// The coverage table; with `gaps`, the open gaps per issue after it.
#[must_use]
pub fn report(rows: &[Row], gaps: bool) -> String {
    let (groups, total) = coverage(rows);
    let mut text = String::from("requirement coverage of the release\n");
    for (group, counts) in &groups {
        text.push_str(&line(group, *counts));
    }
    text.push_str(&line("total", total));
    if gaps {
        let mut by_issue: BTreeMap<u64, Vec<&str>> = BTreeMap::new();
        for row in rows.iter().filter(|row| row.in_release && !row.marked_test) {
            by_issue.entry(row.issue.unwrap_or_default()).or_default().push(&row.id);
        }
        text.push_str("gaps by issue\n");
        for (issue, ids) in by_issue {
            let _ = writeln!(text, "#{issue}: {}", ids.join(", "));
        }
    }
    text
}

/// Problems of a release: every criterion and requirement of the release
/// scope is `test` (owner 2026-12-18, "klingt sehr gut": a release goes only
/// when every criterion of its scope is on `test`, so each gap gets a tagged
/// test at the latest then). One line per issue with its open rows; `later`
/// rows are deferred and do not count.
#[must_use]
pub fn release_gaps(rows: &[Row]) -> Vec<String> {
    let mut by_issue: BTreeMap<Option<u64>, Vec<&str>> = BTreeMap::new();
    for row in rows.iter().filter(|row| row.in_release && !row.marked_test) {
        by_issue.entry(row.issue).or_default().push(&row.id);
    }
    by_issue
        .into_iter()
        .map(|(issue, ids)| {
            let issue = issue.map_or_else(|| "no issue".to_owned(), |issue| format!("#{issue}"));
            format!("release scope: {issue} has gaps: {}", ids.join(", "))
        })
        .collect()
}

#[cfg(test)]
#[path = "requirement_coverage_tests.rs"]
mod tests;
