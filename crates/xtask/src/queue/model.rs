//! The data of GitHub as the queue sees it (`Snapshot`) and the shape of its
//! answer (`Queue`). Ordering lives in `order.rs`, packages in
//! `packages.rs`, context packs in `context.rs`; they share only this file.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Up to six own pull requests may be open at a time: four build threads plus
/// infrastructure work ([D] from the owner's four build threads, 2026-12-08).
pub const OWN_PULL_LIMIT: usize = 6;

/// The label of a pull request for CI, tooling or docs: it does not count
/// toward `OWN_PULL_LIMIT`, so build slots stay free for features
/// (decided by Claude under owner delegation, 2026-12-08).
pub const INFRASTRUCTURE: &str = "infrastructure";
/// At most four packages are named per run, one per builder (owner, 2026-12-08).
pub const PACKAGE_LIMIT: usize = 4;
/// At most four issues in one package (reference, [V]).
pub const BUNDLE_LIMIT: usize = 4;
/// At most four threads build at the same time (owner, 2026-12-08).
pub const BUILDER_LIMIT: usize = 4;
/// The wave of an issue without a wave label and without a bundle in the build order.
pub const LAST_WAVE: u8 = 9;
/// Days after which `ready` with "Geklärt" or `in progress` without work counts as stale.
pub const STALE_DAYS: i64 = 3;
/// At most one package of a recurring task per run, so at least three
/// builders stay on features (decided by Claude under owner delegation,
/// 2026-12-09, okf/ops/recurring.md).
pub const RECURRING_PACKAGE_LIMIT: usize = 1;
/// The folder of the context packs.
pub const PACK_FOLDER: &str = ".loop/context";

/// A sub-issue of an issue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Child {
    pub number: u64,
    pub closed: bool,
}

/// An open issue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Issue {
    pub number: u64,
    pub title: String,
    pub labels: Vec<String>,
    pub created_at: String,
    /// The date of the first owner comment that starts with "Geklärt", "Clarified" or "Owner decision".
    pub geklaert: Option<String>,
    /// The open issues that block it (native "blocked by").
    pub blocked_by: Vec<u64>,
    /// The start of the last open question of a `frage-owner` issue.
    pub question: Option<String>,
    /// The parent issue (native sub-issues).
    pub parent: Option<u64>,
    pub children: Vec<Child>,
    pub body: String,
    /// The texts of the decision comments, no other comment.
    pub decisions: Vec<String>,
    /// When the label `in progress` was put on last.
    pub progress_since: Option<String>,
}

/// The result of the check run "CI Gate" on the head of a pull request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CiGate {
    Success,
    Failure,
    Pending,
    #[default]
    None,
}

/// The merge state GitHub reports for a pull request.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeState {
    Clean,
    Behind,
    Dirty,
    Blocked,
    #[default]
    Unknown,
}

/// An open pull request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pull {
    pub number: u64,
    pub title: String,
    pub branch: String,
    pub author: String,
    pub draft: bool,
    pub created_at: String,
    pub ci_gate: CiGate,
    pub state: MergeState,
    /// The issues it closes ("Closes #n" in its description).
    pub closes: Vec<u64>,
    /// The files of its diff (own pull requests only).
    pub files: Vec<String>,
    /// Its label names.
    pub labels: Vec<String>,
}

/// The conclusion of the last run of a nightly workflow on `main`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Conclusion {
    Success,
    Failure,
    #[default]
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Nightly {
    pub workflow: String,
    pub conclusion: Conclusion,
    pub url: String,
}

/// A failed nightly run whose only failed jobs wait for the owner, and the
/// issues that ask the owner (`owner_waits.rs`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnerWait {
    pub workflow: String,
    pub issues: Vec<u64>,
}

/// A task of `okf/ops/recurring.md` and the day it was done last.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Recurring {
    pub task: String,
    /// Days from one run to the next, at least 1.
    pub every: i64,
    /// `YYYY-MM-DD`: the due day while the task was never done.
    pub first_due: String,
    pub what: String,
    /// `YYYY-MM-DD` of the latest log entry `recurring: <task>`.
    pub last_done: Option<String>,
}

/// The non-comment lines of a gate file such as `mutation-floors.txt`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateFile {
    pub file: String,
    pub lines: Vec<String>,
}

/// A bundle of `okf/architecture/bundles.md`: its dependencies and its build-order step.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BundleInfo {
    pub depends_on: Vec<String>,
    pub wave: u8,
}

/// Everything the queue is computed from. Same snapshot, same queue.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snapshot {
    /// The time of the read, ISO 8601 UTC.
    pub moment: String,
    pub issues: Vec<Issue>,
    pub pulls: Vec<Pull>,
    pub nightly: Vec<Nightly>,
    /// Failed nightly runs that only wait for the owner.
    pub owner_waits: Vec<OwnerWait>,
    /// The names of the remote branches `claude/…`.
    pub branches: Vec<String>,
    /// The bundle graph by key; `core` included.
    pub bundles: BTreeMap<String, BundleInfo>,
    pub gates: Vec<GateFile>,
    pub recurring: Vec<Recurring>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryKind {
    Issue,
    Nightly,
    Recurring,
}

/// A piece of work that may be built now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub kind: EntryKind,
    pub number: Option<u64>,
    pub key: String,
    pub title: String,
    /// 1 (red CI, security bug) to 4 (low priority, follow-up).
    pub stage: u8,
    pub reason: String,
    pub wave: u8,
    pub bundle: Option<String>,
    /// The date of "Geklärt", else of creation.
    pub date: String,
    pub domains: Vec<String>,
    pub parent: Option<u64>,
    /// A child of a parent with a child merged or in progress.
    pub started: bool,
    /// A parent whose children are all closed: its own last package.
    pub closing: bool,
    /// The prioritisation of new work (okf/ops/way-of-working.md).
    pub rank: Rank,
}

/// The five levels of the owner's prioritisation of new work
/// (okf/ops/way-of-working.md), each deciding only on a tie of the one
/// before; the fifth, the ID, is the entry's number.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Rank {
    /// Before the five levels: the owner's focus (label `fokus`), which
    /// comes right after the CI repairs, before security bugs.
    pub focus: bool,
    /// Level 1: the main task (release 1, the requirements file), not a
    /// requirement from a conversation (label `gespräch`).
    pub main: bool,
    /// Level 2: how many open issues it blocks (native "blocked by").
    pub blocks: usize,
    /// Level 3: its system (bundle) is being built, an issue of it is in
    /// progress or named by an open pull request.
    pub building: bool,
    /// Level 4: its size, the checkboxes of its description.
    pub size: usize,
}

/// The state of a recurring task in the answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RecurringLine {
    pub task: String,
    /// `YYYY-MM-DD`.
    pub due: String,
    /// Days from the due day to the snapshot: 0 or more is due.
    pub overdue: i64,
    /// The open pull request of the task, if any.
    pub pull: Option<u64>,
}

/// An issue that may not be built now, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Blocked {
    pub number: u64,
    pub title: String,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageKind {
    /// An existing own pull request that needs work.
    Pull,
    /// A new pull request.
    New,
}

/// One pull request of work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Package {
    /// The file name of the context pack: `pr-12`, `issue-40-41`, `nightly-mutation`.
    pub name: String,
    pub kind: PackageKind,
    pub pull: Option<u64>,
    pub branch: Option<String>,
    pub issues: Vec<u64>,
    /// None for an existing own pull request.
    pub stage: Option<u8>,
    pub bundle: Option<String>,
    pub reason: String,
    /// Why the issues are bundled, or what the pull request needs.
    pub note: String,
    pub pack: String,
    /// Characters of the pack / 4.
    pub tokens: usize,
    pub warning: Option<String>,
}

/// An own pull request and its status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PullLine {
    pub number: u64,
    pub title: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PullSection {
    pub owned: usize,
    pub limit: usize,
    pub room: bool,
    /// The oldest own pull request that is ready to merge.
    pub next: Option<u64>,
    pub lines: Vec<PullLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Builders {
    pub active: usize,
    pub limit: usize,
    pub free: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Question {
    pub number: u64,
    pub title: String,
    pub start: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Stale {
    /// `ready` with "Geklärt" for days, no pull request names it.
    pub issues: Vec<(u64, i64)>,
    /// `in progress` for days without a branch or a pull request.
    pub progress: Vec<(u64, i64)>,
}

/// An open issue of a dependency bundle that comes in a later wave than an
/// issue of a bundle that depends on it: the labels contradict the graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Inversion {
    pub issue: u64,
    pub wave: u8,
    pub dependency: u64,
    pub dependency_wave: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Take the packages.
    Build,
    /// Nothing may be built: clarify, answer questions, idle work.
    Idle,
}

/// The answer of `cargo xtask queue`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Queue {
    pub phase: Phase,
    pub next: Option<Entry>,
    /// All buildable entries in order (for tests and the long output).
    pub buildable: Vec<Entry>,
    pub packages: Vec<Package>,
    #[serde(skip)]
    pub contexts: BTreeMap<String, String>,
    pub blocked: Vec<Blocked>,
    /// `ready` issues without "Geklärt": write the decision comment next.
    pub to_clarify: Vec<u64>,
    pub pulls: PullSection,
    pub builders: Builders,
    pub questions: Vec<Question>,
    pub stale: Stale,
    pub inversions: Vec<Inversion>,
    pub nightly: Vec<Nightly>,
    pub recurring: Vec<RecurringLine>,
}
