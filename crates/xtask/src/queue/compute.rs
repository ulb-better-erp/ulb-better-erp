//! `build_queue`: the whole answer from one snapshot. A pure function: the
//! same snapshot gives the same queue, byte for byte.

use super::clock::days_between;
use super::context::{section_of, with_contexts};
use super::labels::{self, FOLLOW_UP, IN_PROGRESS, QUESTION, READY};
use super::model::{
    BUILDER_LIMIT, Builders, Issue, OWN_PULL_LIMIT, Package, PackageKind, Phase, PullLine, PullSection, Question,
    Queue, STALE_DAYS, Snapshot, Stale,
};
use super::order::{inversions, is_own, issue_entries, nightly_entries, ordered, taken_by, takes_slot};
use super::packages::{packages_of, pull_status};
use super::recurring;
use std::collections::BTreeMap;

fn pull_section(snapshot: &Snapshot) -> PullSection {
    let mut own: Vec<_> = snapshot.pulls.iter().filter(|pull| is_own(pull)).collect();
    own.sort_by_key(|pull| pull.number);
    let mut ready: Vec<_> = own
        .iter()
        .filter(|pull| pull_status(pull) == "ready to merge")
        .collect();
    ready.sort_by(|left, right| (&left.created_at, left.number).cmp(&(&right.created_at, right.number)));
    let slots = own.iter().filter(|pull| takes_slot(pull)).count();
    PullSection {
        owned: slots,
        limit: OWN_PULL_LIMIT,
        room: slots < OWN_PULL_LIMIT,
        next: ready.first().map(|pull| pull.number),
        lines: own
            .iter()
            .map(|pull| PullLine {
                number: pull.number,
                title: pull.title.clone(),
                status: pull_status(pull).to_owned(),
            })
            .collect(),
    }
}

/// `ready` issues without "Geklärt" and without a question, the lowest number first.
fn clarify_list(issues: &[Issue]) -> Vec<u64> {
    let mut found: Vec<u64> = issues
        .iter()
        .filter(|issue| {
            labels::has(issue, READY)
                && !labels::has(issue, QUESTION)
                && !labels::has(issue, FOLLOW_UP)
                && issue.geklaert.is_none()
        })
        .map(|issue| issue.number)
        .collect();
    found.sort_unstable();
    found
}

/// The start of the last numbered question of the open-question section of a body.
#[must_use]
pub fn question_of(body: &str) -> Option<String> {
    let section = section_of(body, &["Open decisions", "Open questions", "Offene Fragen"])?;
    let mut last = section.lines().map(str::trim).filter(|line| {
        let digits = line.chars().take_while(char::is_ascii_digit).count();
        digits > 0 && line[digits..].starts_with(". ")
    });
    last.next_back().map(|line| line.chars().take(160).collect())
}

fn question_list(issues: &[Issue]) -> Vec<Question> {
    let mut found: Vec<Question> = issues
        .iter()
        .filter(|issue| labels::has(issue, QUESTION))
        .map(|issue| Question {
            number: issue.number,
            title: issue.title.clone(),
            start: issue
                .question
                .clone()
                .or_else(|| question_of(&issue.body))
                .unwrap_or_default(),
        })
        .collect();
    found.sort_by_key(|question| question.number);
    found
}

fn has_work(issue: &Issue, taken: &BTreeMap<u64, Vec<u64>>, branches: &[String]) -> bool {
    let tail = format!("-{}", issue.number);
    taken.contains_key(&issue.number) || branches.iter().any(|name| name.ends_with(&tail))
}

fn stale_days(since: Option<&String>, moment: &str) -> Option<i64> {
    since
        .and_then(|since| days_between(since, moment))
        .filter(|days| *days >= STALE_DAYS)
}

fn stale_section(snapshot: &Snapshot, taken: &BTreeMap<u64, Vec<u64>>) -> Stale {
    let moment = snapshot.moment.as_str();
    let issues = snapshot
        .issues
        .iter()
        .filter(|issue| {
            labels::has(issue, READY) && !labels::has(issue, QUESTION) && !taken.contains_key(&issue.number)
        })
        .filter_map(|issue| stale_days(issue.geklaert.as_ref(), moment).map(|days| (issue.number, days)))
        .collect();
    let progress = snapshot
        .issues
        .iter()
        .filter(|issue| labels::has(issue, IN_PROGRESS) && !has_work(issue, taken, &snapshot.branches))
        .filter_map(|issue| stale_days(issue.progress_since.as_ref(), moment).map(|days| (issue.number, days)))
        .collect();
    Stale { issues, progress }
}

/// The builders: issues `in progress`, a stale label not counted.
fn builders_of(issues: &[Issue], stale: &Stale) -> Builders {
    let forgotten: Vec<u64> = stale.progress.iter().map(|(number, _)| *number).collect();
    let active = issues
        .iter()
        .filter(|issue| labels::has(issue, IN_PROGRESS) && !forgotten.contains(&issue.number))
        .count();
    Builders {
        active,
        limit: BUILDER_LIMIT,
        free: BUILDER_LIMIT.saturating_sub(active),
    }
}

/// The packages with only issue numbers that exist: the tail of a branch
/// name like `claude/topic-1796761426` is a time stamp, not an issue.
fn known_issues_only(mut packages: Vec<Package>, snapshot: &Snapshot) -> Vec<Package> {
    for package in &mut packages {
        package
            .issues
            .retain(|number| snapshot.issues.iter().any(|issue| issue.number == *number));
    }
    packages
}

/// The full run is red: a red nightly or any open `blocks-ci` issue, also one
/// in progress or named by a pull request (okf/ops/way-of-working.md). A
/// nightly run that only waits for the owner is not red (`owner_waits.rs`).
fn is_red(snapshot: &Snapshot) -> bool {
    snapshot
        .issues
        .iter()
        .any(|issue| labels::has(issue, labels::BLOCKS_CI))
        || snapshot
            .nightly
            .iter()
            .any(|night| super::owner_waits::counts_red(night, snapshot))
}

/// New work only as far as builders are free (#612): repairs (stage 1) and
/// pull requests that need work always go out.
fn within_builders(packages: Vec<Package>, free: usize) -> Vec<Package> {
    let mut left = free;
    packages
        .into_iter()
        .filter(|package| {
            if package.kind != PackageKind::New || package.stage == Some(1) {
                return true;
            }
            let fits = left > 0;
            left = left.saturating_sub(1);
            fits
        })
        .collect()
}

/// The order of the work and the packages, from one snapshot.
#[must_use]
pub fn build_queue(snapshot: &Snapshot) -> Queue {
    let taken = taken_by(&snapshot.pulls);
    let (entries, blocked) = issue_entries(snapshot);
    let recurring = recurring::lines_of(snapshot);
    let buildable = ordered([entries, nightly_entries(snapshot), recurring::entries_of(&recurring)].concat());
    let stale = stale_section(snapshot, &taken);
    let builders = builders_of(&snapshot.issues, &stale);
    let (packages, contexts) = with_contexts(
        within_builders(
            known_issues_only(packages_of(&buildable, &snapshot.pulls, is_red(snapshot)), snapshot),
            builders.free,
        ),
        snapshot,
    );
    Queue {
        phase: if packages.is_empty() { Phase::Idle } else { Phase::Build },
        next: buildable.first().cloned(),
        buildable,
        packages,
        contexts,
        blocked,
        to_clarify: clarify_list(&snapshot.issues),
        pulls: pull_section(snapshot),
        builders,
        questions: question_list(&snapshot.issues),
        stale,
        inversions: inversions(snapshot),
        nightly: snapshot.nightly.clone(),
        recurring,
    }
}
