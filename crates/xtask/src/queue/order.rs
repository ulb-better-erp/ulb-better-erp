//! Which issues may be built now, and in which order. The rules of the order
//! live here and in their tests, nowhere as prose (reference #697).

use super::labels::{self, FOLLOW_UP, IN_PROGRESS, IN_REVIEW, LATER, QUESTION};
use super::model::{Blocked, BundleInfo, Entry, EntryKind, INFRASTRUCTURE, Inversion, Issue, Pull, Rank, Snapshot};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// The issue numbers an own pull request names: "Part of #n" or "Closes #n",
/// and for a branch `claude/…` also `#n` in its title and, for the queue's own
/// branch names `claude/issue-<n>-…`, the trailing `-n` (#612: a branch
/// `claude/bump-node-24` names no issue 24).
#[must_use]
pub fn named_by(pull: &Pull) -> BTreeSet<u64> {
    let mut numbers: BTreeSet<u64> = pull.closes.iter().copied().collect();
    if is_own(pull) {
        numbers.extend(pull.title.split('#').skip(1).filter_map(leading_number));
        if pull.branch.starts_with("claude/issue-")
            && let Some((_, tail)) = pull.branch.rsplit_once('-')
        {
            numbers.extend(tail.parse::<u64>().ok());
        }
    }
    numbers
}

fn leading_number(text: &str) -> Option<u64> {
    let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

/// A pull request of this loop: its branch starts with `claude/`.
#[must_use]
pub fn is_own(pull: &Pull) -> bool {
    pull.branch.starts_with("claude/")
}

/// An own pull request that takes a build slot: not labelled `infrastructure`
/// not from the branch of a recurring task (okf/ops/recurring.md), and still
/// needing work. One that only waits for its CI or the merge queue takes none
/// (owner, 2026-12-09: "Warten können die PR ja selbst via merge queues").
#[must_use]
pub fn takes_slot(pull: &Pull) -> bool {
    is_own(pull)
        && !pull.labels.iter().any(|label| label == INFRASTRUCTURE)
        && super::recurring::task_of_branch(&pull.branch).is_none()
        && super::packages::pull_action(super::packages::pull_status(pull)).is_some()
}

/// The pull requests that name each issue, the lowest number first.
#[must_use]
pub fn taken_by(pulls: &[Pull]) -> BTreeMap<u64, Vec<u64>> {
    let mut sorted: Vec<&Pull> = pulls.iter().collect();
    sorted.sort_by_key(|pull| pull.number);
    let mut taken: BTreeMap<u64, Vec<u64>> = BTreeMap::new();
    for pull in sorted {
        for number in named_by(pull) {
            taken.entry(number).or_default().push(pull.number);
        }
    }
    taken
}

/// The issues with the labels a child takes from its parent.
#[must_use]
pub fn with_inherited_labels(issues: &[Issue]) -> Vec<Issue> {
    let labels_of: BTreeMap<u64, &[String]> = issues
        .iter()
        .map(|issue| (issue.number, issue.labels.as_slice()))
        .collect();
    issues
        .iter()
        .map(|issue| match issue.parent.and_then(|parent| labels_of.get(&parent)) {
            Some(parent) => Issue {
                labels: labels::inherited(&issue.labels, parent),
                ..issue.clone()
            },
            None => issue.clone(),
        })
        .collect()
}

/// Bundle and wave of an issue, or the problems with its labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub bundle: Option<String>,
    pub wave: u8,
    pub problems: Vec<String>,
}

#[must_use]
pub fn placement(issue: &Issue, graph: &BTreeMap<String, BundleInfo>) -> Placement {
    let mut problems = Vec::new();
    let bundle = labels::bundle(issue, graph).unwrap_or_else(|problem| {
        problems.push(problem);
        None
    });
    let wave = labels::wave(issue, bundle.as_deref(), graph).unwrap_or_else(|problem| {
        problems.push(problem);
        super::model::LAST_WAVE
    });
    Placement { bundle, wave, problems }
}

/// An open issue that holds back the bundles depending on its bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Gate {
    number: u64,
    bundle: String,
    wave: u8,
}

/// What the reasons of every issue are computed from.
#[derive(Debug)]
struct Facts<'a> {
    graph: &'a BTreeMap<String, BundleInfo>,
    taken: BTreeMap<u64, Vec<u64>>,
    places: BTreeMap<u64, Placement>,
    gates: Vec<Gate>,
}

fn is_busy(issue: &Issue, taken: &BTreeMap<u64, Vec<u64>>) -> bool {
    labels::has(issue, IN_PROGRESS) || labels::has(issue, IN_REVIEW) || taken.contains_key(&issue.number)
}

/// The bundles with an issue in progress or named by an open pull request.
fn building_bundles(issues: &[Issue], facts: &Facts) -> BTreeSet<String> {
    issues
        .iter()
        .filter(|issue| is_busy(issue, &facts.taken))
        .filter_map(|issue| facts.places.get(&issue.number).and_then(|place| place.bundle.clone()))
        .collect()
}

/// The levels 1 to 4 of the prioritisation of `issue`.
fn rank_of_issue(issue: &Issue, issues: &[Issue], place: &Placement, building: &BTreeSet<String>) -> Rank {
    Rank {
        focus: labels::has(issue, labels::FOCUS),
        main: !labels::has(issue, labels::CONVERSATION),
        blocks: issues
            .iter()
            .filter(|other| other.blocked_by.contains(&issue.number))
            .count(),
        building: place.bundle.as_ref().is_some_and(|bundle| building.contains(bundle)),
        size: issue
            .body
            .lines()
            .map(str::trim_start)
            .filter(|line| line.starts_with("- [ ]") || line.starts_with("- [x]") || line.starts_with("- [X]"))
            .count(),
    }
}

fn has_open_children(issue: &Issue) -> bool {
    issue.children.iter().any(|child| !child.closed)
}

/// An issue gates when it has a bundle, is no work for later and has no open
/// children (its children gate instead).
fn gate_of(issue: &Issue, place: &Placement) -> Option<Gate> {
    // A follow-up never holds back a dependent bundle: it is extra work on a
    // bundle that is otherwise done (owner, 2026-12-09: no waiting).
    let later = LATER.iter().any(|label| labels::has(issue, label)) || labels::has(issue, FOLLOW_UP);
    let bundle = place.bundle.clone()?;
    (!later && !has_open_children(issue)).then_some(Gate {
        number: issue.number,
        bundle,
        wave: place.wave,
    })
}

impl<'a> Facts<'a> {
    fn new(issues: &[Issue], pulls: &[Pull], graph: &'a BTreeMap<String, BundleInfo>) -> Self {
        let taken = taken_by(pulls);
        let places: BTreeMap<u64, Placement> = issues
            .iter()
            .map(|issue| (issue.number, placement(issue, graph)))
            .collect();
        let mut gates = Vec::new();
        for issue in issues {
            gates.extend(gate_of(issue, &places[&issue.number]));
        }
        gates.sort_by_key(|gate| gate.number);
        Self {
            graph,
            taken,
            places,
            gates,
        }
    }

    /// The gates of the dependency bundles of `place` in the same or an earlier wave.
    fn gates_for(&self, place: &Placement) -> Vec<&Gate> {
        let Some(info) = place.bundle.as_ref().and_then(|bundle| self.graph.get(bundle)) else {
            return Vec::new();
        };
        self.gates
            .iter()
            .filter(|gate| info.depends_on.contains(&gate.bundle) && gate.wave <= place.wave)
            .collect()
    }
}

/// "Geklärt" is needed from stage 2 on, but not for a follow-up (reference, round 4).
fn needs_geklaert(issue: &Issue, stage: u8) -> bool {
    stage > 1 && issue.geklaert.is_none() && !labels::has(issue, FOLLOW_UP)
}

fn label_reasons(issue: &Issue) -> impl Iterator<Item = String> + '_ {
    [QUESTION, IN_PROGRESS, IN_REVIEW, labels::WAITS_FOR_ACCEPTANCE]
        .into_iter()
        .filter(|label| labels::has(issue, label))
        .map(str::to_owned)
}

fn graph_reasons(issue: &Issue, place: &Placement, facts: &Facts) -> Vec<String> {
    let mut reasons: Vec<String> = place.problems.clone();
    let mut blockers = issue.blocked_by.clone();
    blockers.sort_unstable();
    reasons.extend(blockers.iter().map(|number| format!("blocked by #{number}")));
    // The owner's focus does not wait for open issues of the bundles it
    // depends on, only for its own blockers (owner, 2026-12-18).
    if !labels::has(issue, labels::FOCUS) {
        reasons.extend(
            facts
                .gates_for(place)
                .iter()
                .map(|gate| format!("needs #{} of bundle `{}`", gate.number, gate.bundle)),
        );
    }
    let mut open: Vec<u64> = issue
        .children
        .iter()
        .filter(|child| !child.closed)
        .map(|child| child.number)
        .collect();
    open.sort_unstable();
    if !open.is_empty() {
        let list: Vec<String> = open.iter().map(|number| format!("#{number}")).collect();
        reasons.push(format!("children open: {}", list.join(", ")));
    }
    reasons
}

/// The reasons an issue may not be built now, in a fixed order.
fn reasons_of(issue: &Issue, stage: u8, facts: &Facts) -> Vec<String> {
    let place = &facts.places[&issue.number];
    let mut reasons: Vec<String> = label_reasons(issue).collect();
    reasons.extend(graph_reasons(issue, place, facts));
    if needs_geklaert(issue, stage) {
        reasons.push("no Geklärt".to_owned());
    }
    let pulls = facts.taken.get(&issue.number).map_or(&[][..], Vec::as_slice);
    reasons.extend(pulls.iter().map(|number| format!("pull request #{number}")));
    // Several slices of one bundle may be built at the same time when none
    // waits for another (blocked-by, above); overlap is caught by the
    // merge-conflict check of the CI (owner, 2026-12-08: four parallel
    // build threads; [D] in okf/ops/queue.md).
    reasons
}

/// The parents with a child that is closed or being built: they are finished first.
fn started_parents(issues: &[Issue], taken: &BTreeMap<u64, Vec<u64>>) -> BTreeSet<u64> {
    let mut started = BTreeSet::new();
    for issue in issues {
        if let (Some(parent), true) = (issue.parent, is_busy(issue, taken)) {
            started.insert(parent);
        }
        if issue.children.iter().any(|child| child.closed) {
            started.insert(issue.number);
        }
    }
    started
}

fn entry_of(
    issue: &Issue,
    (stage, reason): (u8, &str),
    place: &Placement,
    started: &BTreeSet<u64>,
    rank: Rank,
) -> Entry {
    Entry {
        kind: EntryKind::Issue,
        number: Some(issue.number),
        key: issue.number.to_string(),
        title: issue.title.clone(),
        stage,
        reason: reason.to_owned(),
        wave: place.wave,
        bundle: place.bundle.clone(),
        date: issue.geklaert.clone().unwrap_or_else(|| issue.created_at.clone()),
        domains: labels::domains(issue),
        parent: issue.parent,
        started: issue.parent.is_some_and(|parent| started.contains(&parent)),
        closing: !issue.children.is_empty(),
        rank,
    }
}

/// The buildable entries of the issues and the blocked issues with reasons.
#[must_use]
pub fn issue_entries(snapshot: &Snapshot) -> (Vec<Entry>, Vec<Blocked>) {
    let issues = with_inherited_labels(&snapshot.issues);
    let facts = Facts::new(&issues, &snapshot.pulls, &snapshot.bundles);
    let started = started_parents(&issues, &facts.taken);
    let building = building_bundles(&issues, &facts);
    let (mut entries, mut blocked) = (Vec::new(), Vec::new());
    for issue in &issues {
        let Some(found) = labels::stage(issue) else { continue };
        let reasons = reasons_of(issue, found.0, &facts);
        if reasons.is_empty() {
            let place = &facts.places[&issue.number];
            let rank = rank_of_issue(issue, &issues, place, &building);
            entries.push(entry_of(issue, found, place, &started, rank));
        } else {
            blocked.push(Blocked {
                number: issue.number,
                title: issue.title.clone(),
                reasons,
            });
        }
    }
    blocked.sort_by_key(|item| item.number);
    (entries, blocked)
}

/// Open issues whose labels put a dependency later than its dependent.
#[must_use]
pub fn inversions(snapshot: &Snapshot) -> Vec<Inversion> {
    let issues = with_inherited_labels(&snapshot.issues);
    let facts = Facts::new(&issues, &snapshot.pulls, &snapshot.bundles);
    let mut found = Vec::new();
    for issue in issues
        .iter()
        .filter(|issue| !LATER.iter().any(|label| labels::has(issue, label)))
    {
        let place = &facts.places[&issue.number];
        let Some(info) = place.bundle.as_ref().and_then(|bundle| facts.graph.get(bundle)) else {
            continue;
        };
        found.extend(
            facts
                .gates
                .iter()
                .filter(|gate| info.depends_on.contains(&gate.bundle) && gate.wave > place.wave)
                .map(|gate| Inversion {
                    issue: issue.number,
                    wave: place.wave,
                    dependency: gate.number,
                    dependency_wave: gate.wave,
                }),
        );
    }
    found.sort_by_key(|item| (item.issue, item.dependency));
    found
}

/// A red nightly run is stage 1, unless an open `blocks-ci` issue stands for it.
#[must_use]
pub fn nightly_entries(snapshot: &Snapshot) -> Vec<Entry> {
    if snapshot
        .issues
        .iter()
        .any(|issue| labels::has(issue, labels::BLOCKS_CI))
    {
        return Vec::new();
    }
    snapshot
        .nightly
        .iter()
        .filter(|night| super::owner_waits::counts_red(night, snapshot))
        .map(|night| Entry {
            kind: EntryKind::Nightly,
            number: None,
            key: night.workflow.trim_end_matches(".yml").to_owned(),
            title: format!("Nightly run red: {} ({})", night.workflow, night.url),
            stage: 1,
            reason: "nightly failure".to_owned(),
            wave: 1,
            bundle: None,
            date: snapshot.moment.clone(),
            domains: Vec::new(),
            parent: None,
            started: false,
            closing: false,
            rank: Rank::default(),
        })
        .collect()
}

/// A repair of red CI: a red nightly run or a `blocks-ci` issue (stage 1,
/// not a security bug).
#[must_use]
pub fn is_ci_repair(entry: &Entry) -> bool {
    entry.stage == 1 && !(entry.kind == EntryKind::Issue && entry.reason != labels::BLOCKS_CI)
}

/// New work in the owner's focus (label `fokus`, also inherited): it comes
/// right after the CI repairs and starts also while the nightly is red
/// (owner, 2026-12-18).
#[must_use]
pub fn is_focus(entry: &Entry) -> bool {
    entry.stage != 1 && entry.rank.focus
}

/// The sort key: CI repairs, then the owner's focus, then security bugs, then a due
/// recurring task, then new work by the owner's five levels
/// (okf/ops/way-of-working.md): main task, blocks others, system being
/// built, smallest, ID.
type Key<'a> = (u8, bool, Reverse<usize>, bool, usize, Option<u64>, &'a str);

fn key_of(entry: &Entry) -> Key<'_> {
    let rank = &entry.rank;
    let tier = if is_ci_repair(entry) {
        0
    } else if is_focus(entry) {
        1
    } else if entry.stage == 1 {
        2
    } else if entry.kind == EntryKind::Recurring {
        3
    } else {
        4
    };
    (
        tier,
        !rank.main,
        Reverse(rank.blocks),
        !rank.building,
        rank.size,
        entry.number,
        &entry.key,
    )
}

/// CI repairs, the owner's focus, security bugs, a due recurring task,
/// then the five levels of new work.
#[must_use]
pub fn ordered(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by(|left, right| key_of(left).cmp(&key_of(right)));
    entries
}
