//! Scenario tests of the queue: one snapshot in, the queue out.

use super::compute::{build_queue, question_of};
use super::model::{
    BundleInfo, Child, CiGate, Conclusion, EntryKind, Issue, MergeState, Nightly, PackageKind, Phase, Pull, Snapshot,
};
use super::order::{named_by, taken_by};
use super::packages::{pull_status, slug_of};
use std::collections::BTreeMap;

const MOMENT: &str = "2026-12-10T12:00:00Z";

fn bundles() -> BTreeMap<String, BundleInfo> {
    let info = |deps: &[&str], wave: u8| BundleInfo {
        depends_on: deps.iter().map(|dep| (*dep).to_owned()).collect(),
        wave,
    };
    BTreeMap::from([
        ("core".to_owned(), info(&[], 1)),
        ("gitlab-sync".to_owned(), info(&["core"], 1)),
        ("work-items".to_owned(), info(&["gitlab-sync"], 1)),
        ("board".to_owned(), info(&["work-items"], 1)),
        ("chat".to_owned(), info(&["core"], 2)),
        ("wiki".to_owned(), info(&["gitlab-sync"], 2)),
    ])
}

fn issue(number: u64, labels: &[&str]) -> Issue {
    Issue {
        number,
        title: format!("Issue {number}"),
        labels: labels.iter().map(|label| (*label).to_owned()).collect(),
        created_at: format!("2026-12-01T00:00:{:02}Z", number % 60),
        geklaert: Some(format!("2026-12-02T00:00:{:02}Z", number % 60)),
        ..Issue::default()
    }
}

fn pull(number: u64, branch: &str) -> Pull {
    Pull {
        number,
        title: format!("Pull {number}"),
        branch: branch.to_owned(),
        created_at: format!("2026-12-03T00:00:{:02}Z", number % 60),
        ci_gate: CiGate::Success,
        state: MergeState::Clean,
        ..Pull::default()
    }
}

fn snapshot(issues: Vec<Issue>, pulls: Vec<Pull>) -> Snapshot {
    Snapshot {
        moment: MOMENT.to_owned(),
        issues,
        pulls,
        bundles: bundles(),
        ..Snapshot::default()
    }
}

fn order_of(data: &Snapshot) -> Vec<String> {
    build_queue(data)
        .buildable
        .iter()
        .map(|entry| entry.key.clone())
        .collect()
}

fn reasons_of(data: &Snapshot, number: u64) -> Vec<String> {
    build_queue(data)
        .blocked
        .into_iter()
        .find(|item| item.number == number)
        .map(|item| item.reasons)
        .unwrap_or_default()
}

#[test]
fn ready_issues_need_geklaert_but_stage_one_and_follow_ups_do_not() {
    let mut plain = issue(1, &["ready"]);
    plain.geklaert = None;
    let mut red = issue(2, &["blocks-ci"]);
    red.geklaert = None;
    let mut follow = issue(3, &["follow-up"]);
    follow.geklaert = None;
    let mut high = issue(4, &["prio:hoch"]);
    high.geklaert = None;
    let data = snapshot(vec![plain, red, follow, high, issue(5, &["feature"])], vec![]);
    assert_eq!(order_of(&data), vec!["2", "3"]);
    assert_eq!(reasons_of(&data, 1), vec!["no Geklärt"]);
    assert_eq!(reasons_of(&data, 4), vec!["no Geklärt"]);
    assert!(build_queue(&data).blocked.iter().all(|item| item.number != 5));
}

#[test]
fn reasons_come_in_a_fixed_order() {
    let mut full = issue(
        10,
        &[
            "ready",
            "frage-owner",
            "in progress",
            "in review",
            "bundle:board",
            "wave:x",
        ],
    );
    full.blocked_by = vec![12, 11];
    full.children = vec![
        Child {
            number: 14,
            closed: false,
        },
        Child {
            number: 13,
            closed: false,
        },
        Child {
            number: 15,
            closed: true,
        },
    ];
    full.geklaert = None;
    let gate = issue(20, &["bundle:work-items", "wave:1"]);
    let mut pulls = vec![pull(30, "claude/other-10")];
    pulls[0].closes = vec![10];
    let data = snapshot(vec![full, gate], pulls);
    assert_eq!(
        reasons_of(&data, 10),
        vec![
            "frage-owner",
            "in progress",
            "in review",
            "invalid wave `x`",
            "blocked by #11",
            "blocked by #12",
            "needs #20 of bundle `work-items`",
            "children open: #13, #14",
            "no Geklärt",
            "pull request #30",
        ]
    );
}

#[test]
fn label_problems_block() {
    let data = snapshot(
        vec![
            issue(1, &["ready", "bundle:jira"]),
            issue(2, &["ready", "bundle:chat", "bundle:wiki"]),
        ],
        vec![],
    );
    assert_eq!(reasons_of(&data, 1), vec!["unknown bundle `jira`"]);
    assert_eq!(reasons_of(&data, 2), vec!["several bundle labels"]);
}

#[test]
fn an_open_issue_of_a_direct_dependency_in_the_same_or_an_earlier_wave_holds_back() {
    let data = snapshot(
        vec![
            issue(1, &["ready", "bundle:board", "wave:2"]),
            issue(2, &["bundle:work-items", "wave:2"]),
            issue(3, &["bundle:work-items", "wave:3"]),
            issue(4, &["bundle:work-items", "wave:1", "idea"]),
            issue(5, &["bundle:work-items", "wave:1", "in discussion"]),
            issue(6, &["bundle:gitlab-sync", "wave:1"]),
            issue(7, &["bundle:chat", "wave:1"]),
        ],
        vec![],
    );
    assert_eq!(reasons_of(&data, 1), vec!["needs #2 of bundle `work-items`"]);
    let inversions = build_queue(&data).inversions;
    assert_eq!(inversions.len(), 1);
    assert_eq!(
        (
            inversions[0].issue,
            inversions[0].wave,
            inversions[0].dependency,
            inversions[0].dependency_wave
        ),
        (1, 2, 3, 3)
    );
}

#[test]
fn a_parent_with_open_children_does_not_hold_back_but_its_children_do() {
    let mut parent = issue(2, &["bundle:work-items"]);
    parent.children = vec![Child {
        number: 3,
        closed: false,
    }];
    let mut child = issue(3, &[]);
    child.parent = Some(2);
    let data = snapshot(vec![issue(1, &["ready", "bundle:board"]), parent, child], vec![]);
    assert_eq!(reasons_of(&data, 1), vec!["needs #3 of bundle `work-items`"]);
    let mut closed = data.clone();
    closed.issues[1].children[0].closed = true;
    closed.issues.pop();
    assert_eq!(reasons_of(&closed, 1), vec!["needs #2 of bundle `work-items`"]);
}

#[test]
fn the_bundle_wave_of_the_build_order_is_the_default() {
    let data = snapshot(
        vec![issue(1, &["ready", "bundle:wiki"]), issue(2, &["bundle:gitlab-sync"])],
        vec![],
    );
    assert_eq!(reasons_of(&data, 1), vec!["needs #2 of bundle `gitlab-sync`"]);
    let later = snapshot(
        vec![
            issue(1, &["ready", "bundle:wiki"]),
            issue(2, &["bundle:gitlab-sync", "wave:3"]),
        ],
        vec![],
    );
    assert_eq!(order_of(&later), vec!["1"]);
    assert_eq!(build_queue(&later).buildable[0].wave, 2);
}

#[test]
fn slices_of_a_bundle_being_built_stay_buildable_unless_blocked() {
    let data = snapshot(
        vec![
            issue(1, &["ready", "bundle:chat"]),
            issue(2, &["in progress", "bundle:chat"]),
            issue(3, &["in progress", "bundle:chat"]),
        ],
        vec![],
    );
    assert_eq!(reasons_of(&data, 1), Vec::<String>::new());
    let mut waiting = issue(1, &["ready", "bundle:chat"]);
    waiting.blocked_by = vec![2];
    let blocked = snapshot(vec![waiting, issue(2, &["in progress", "bundle:chat"])], vec![]);
    assert_eq!(reasons_of(&blocked, 1), vec!["blocked by #2"]);
}

#[test]
fn a_child_takes_priority_bundle_and_wave_of_its_parent() {
    let mut parent = issue(1, &["prio:hoch", "bundle:chat", "wave:4"]);
    parent.children = vec![Child {
        number: 2,
        closed: false,
    }];
    let mut child = issue(2, &["ready"]);
    child.parent = Some(1);
    let queue = build_queue(&snapshot(vec![parent, child], vec![]));
    let entry = &queue.buildable[0];
    assert_eq!(
        (entry.key.as_str(), entry.stage, entry.wave, entry.bundle.as_deref()),
        ("2", 2, 4, Some("chat"))
    );
}

#[test]
fn order_is_repairs_then_the_five_levels() {
    let mut started_parent = issue(50, &["bundle:wiki"]);
    started_parent.children = vec![
        Child {
            number: 51,
            closed: true,
        },
        Child {
            number: 52,
            closed: false,
        },
    ];
    let mut started = issue(52, &["ready", "wave:3"]);
    started.parent = Some(50);
    started.geklaert = Some("2026-12-09T00:00:00Z".to_owned());
    let mut old = issue(43, &["ready", "wave:3"]);
    old.geklaert = Some("2026-12-01T00:00:00Z".to_owned());
    let mut data = snapshot(
        vec![
            issue(40, &["ready", "wave:3"]),
            issue(41, &["ready", "wave:3"]),
            old,
            issue(44, &["ready", "wave:2"]),
            issue(45, &["prio:niedrig", "wave:1"]),
            issue(46, &["prio:hoch", "wave:5"]),
            issue(47, &["bug", "domain:security"]),
            issue(48, &["blocks-ci"]),
            started_parent,
            started,
        ],
        vec![],
    );
    let first = data.issues[0].clone();
    data.issues[1].geklaert = first.geklaert;
    data.issues[1].created_at = first.created_at;
    data.nightly = vec![Nightly {
        workflow: "mutation.yml".to_owned(),
        conclusion: Conclusion::Failure,
        url: "u".to_owned(),
    }];
    // Repairs first (red CI before the security bug); the rest are all main
    // task, block nothing, have no system being built and no checkboxes, so
    // the ID decides (okf/ops/way-of-working.md).
    assert_eq!(
        order_of(&data),
        vec!["48", "47", "40", "41", "43", "44", "45", "46", "52"]
    );
    data.issues.remove(7);
    assert_eq!(order_of(&data)[..2], ["mutation".to_owned(), "47".to_owned()]);
}

#[test]
fn only_red_nightly_runs_count() {
    let mut data = snapshot(vec![], vec![]);
    data.nightly = vec![
        Nightly {
            workflow: "a.yml".to_owned(),
            conclusion: Conclusion::Success,
            url: String::new(),
        },
        Nightly {
            workflow: "b.yml".to_owned(),
            conclusion: Conclusion::None,
            url: String::new(),
        },
    ];
    assert_eq!(build_queue(&data).buildable, Vec::new());
    data.nightly[0].conclusion = Conclusion::Failure;
    let queue = build_queue(&data);
    assert_eq!(queue.buildable[0].kind, EntryKind::Nightly);
    assert_eq!(queue.buildable[0].title, "Nightly run red: a.yml ()");
    assert_eq!(queue.packages[0].name, "nightly-a");
    assert_eq!(queue.packages[0].branch.as_deref(), Some("claude/nightly-a"));
    assert_eq!(queue.packages[0].note, "no issue: nightly failure");
}

#[test]
fn pull_requests_name_issues() {
    let mut own = pull(5, "claude/issue-12-12");
    own.title = "Fix #13 and #14x".to_owned();
    own.closes = vec![11];
    assert_eq!(named_by(&own).into_iter().collect::<Vec<_>>(), vec![11, 12, 13, 14]);
    let mut foreign = pull(6, "renovate/x-15");
    foreign.title = "#16".to_owned();
    foreign.closes = vec![17];
    assert_eq!(named_by(&foreign).into_iter().collect::<Vec<_>>(), vec![17]);
    let mut first = pull(8, "claude/issue-1-1");
    first.closes = vec![2];
    let second = pull(7, "claude/issue-2-2");
    assert_eq!(taken_by(&[first, second])[&2], vec![7, 8]);
}

#[test]
fn statuses_and_slugs() {
    let cases = [
        (true, MergeState::Dirty, CiGate::Failure, "draft"),
        (false, MergeState::Dirty, CiGate::Failure, "conflict"),
        (false, MergeState::Behind, CiGate::Failure, "ci red"),
        (false, MergeState::Behind, CiGate::Pending, "ci pending"),
        (false, MergeState::Behind, CiGate::Success, "behind main"),
        (false, MergeState::Unknown, CiGate::Success, "state unknown"),
        (false, MergeState::Blocked, CiGate::None, "no ci"),
        (false, MergeState::Clean, CiGate::Success, "ready to merge"),
    ];
    for (draft, state, ci_gate, expected) in cases {
        assert_eq!(
            pull_status(&Pull {
                draft,
                ci_gate,
                state,
                ..Pull::default()
            }),
            expected
        );
    }
    for (status, action) in [
        ("draft", Some("finish it and mark it ready for review")),
        ("conflict", Some("resolve the conflict with main")),
        ("ci red", Some("repair the red CI")),
        ("behind main", Some("bring it up to date with main")),
        ("no ci", Some("start its CI")),
        ("ci pending", None),
        ("ready to merge", None),
    ] {
        assert_eq!(super::packages::pull_action(status), action, "{status}");
    }
    assert_eq!(slug_of("Größe: Board -- WIP limits per column!"), "gr-e-board-wip");
    assert_eq!(
        slug_of("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa b"),
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    );
    assert_eq!(
        slug_of("abcdefghijklmnopqrstuvwxyzabcdefghijklm- b"),
        "abcdefghijklmnopqrstuvwxyzabcdefghijklm"
    );
}

#[test]
fn a_time_stamp_at_the_end_of_a_branch_is_no_issue() {
    let mut stamped = pull(1, "claude/central-lists-1796761426");
    stamped.draft = true;
    let mut numbered = pull(2, "claude/issue-10-10");
    numbered.draft = true;
    let queue = build_queue(&snapshot(vec![issue(10, &["in progress"])], vec![stamped, numbered]));
    let issues: Vec<Vec<u64>> = queue.packages.iter().map(|work| work.issues.clone()).collect();
    assert_eq!(issues, vec![Vec::<u64>::new(), vec![10]]);
}

#[test]
fn infrastructure_pull_requests_leave_the_build_slots_free() {
    let mut pulls: Vec<Pull> = (1..=6)
        .map(|number| {
            let mut draft = pull(number, &format!("claude/p{number}"));
            draft.draft = true;
            draft
        })
        .collect();
    let issues = vec![issue(10, &["ready", "bundle:chat"])];
    let full = build_queue(&snapshot(issues.clone(), pulls.clone()));
    assert!(!full.pulls.room);
    assert!(full.packages.iter().all(|work| work.kind != PackageKind::New));
    for pull in &mut pulls[..3] {
        pull.labels = vec!["infrastructure".to_owned()];
    }
    pulls[3].labels = vec!["documentation".to_owned()];
    let freed = build_queue(&snapshot(issues, pulls));
    assert_eq!((freed.pulls.owned, freed.pulls.room), (3, true));
    assert_eq!(freed.pulls.lines.len(), 6);
    let new: Vec<&str> = freed
        .packages
        .iter()
        .filter(|work| work.kind == PackageKind::New)
        .map(|work| work.name.as_str())
        .collect();
    assert_eq!(new, vec!["issue-10"]);
}

#[test]
fn own_pull_requests_need_room_and_come_before_new_work() {
    let mut pulls: Vec<Pull> = (1..=3)
        .map(|number| pull(number, &format!("claude/p{number}")))
        .collect();
    pulls[1].draft = true;
    pulls[2].ci_gate = CiGate::Pending;
    pulls.push(pull(4, "renovate/x"));
    let issues = vec![
        issue(10, &["ready", "bundle:chat"]),
        issue(11, &["ready", "bundle:wiki"]),
        issue(12, &["bug", "domain:security"]),
    ];
    let queue = build_queue(&snapshot(issues.clone(), pulls.clone()));
    let names: Vec<&str> = queue.packages.iter().map(|work| work.name.as_str()).collect();
    assert_eq!(names, vec!["issue-12", "pr-2", "issue-10", "issue-11"]);
    assert_eq!(queue.pulls.limit, 6);
    assert_eq!(queue.packages[1].kind, PackageKind::Pull);
    assert_eq!(queue.packages[1].note, "finish it and mark it ready for review");
    assert_eq!(queue.packages[1].reason, "open pull request: draft");
    assert_eq!(
        (queue.pulls.owned, queue.pulls.room, queue.pulls.next),
        (1, true, Some(1)),
        "only the draft needs work; waiting for CI or the queue takes no slot"
    );
    pulls.extend((5..=9).map(|number| {
        let mut draft = pull(number, &format!("claude/p{number}"));
        draft.draft = true;
        draft
    }));
    let full = build_queue(&snapshot(issues.clone(), pulls.clone()));
    let names: Vec<&str> = full.packages.iter().map(|work| work.name.as_str()).collect();
    assert_eq!(names, vec!["issue-12", "pr-2", "pr-5", "pr-6", "pr-7", "pr-8", "pr-9"]);
    assert!(!full.pulls.room);
    let mut second_red = issues;
    second_red.push(issue(13, &["bug", "domain:security"]));
    let over = build_queue(&snapshot(second_red, pulls));
    assert_eq!(
        over.packages
            .iter()
            .filter(|work| work.kind == PackageKind::New)
            .count(),
        1
    );
}

#[test]
fn at_most_four_packages_and_slices_of_one_bundle_in_parallel() {
    let issues = vec![
        issue(1, &["ready", "bundle:chat", "wave:2"]),
        issue(2, &["ready", "bundle:chat", "wave:3"]),
        issue(3, &["ready", "domain:ui"]),
        issue(4, &["ready", "domain:ai"]),
        issue(5, &["ready", "domain:mail"]),
        issue(6, &["ready", "domain:wiki"]),
    ];
    let queue = build_queue(&snapshot(issues, vec![]));
    let names: Vec<&str> = queue.packages.iter().map(|work| work.name.as_str()).collect();
    assert_eq!(names, vec!["issue-1", "issue-2", "issue-3", "issue-4"]);
    assert_eq!((queue.builders.limit, queue.builders.free), (4, 4));
    assert_eq!(queue.packages[1].bundle.as_deref(), Some("chat"));
    assert_eq!(queue.phase, Phase::Build);
    assert_eq!(queue.packages[0].bundle.as_deref(), Some("chat"));
    assert_eq!(queue.packages[0].branch.as_deref(), Some("claude/issue-1-1"));
    assert_eq!(queue.packages[0].stage, Some(3));
    assert_eq!(queue.packages[0].note, "one slice of bundle `chat`: one pull request");
    assert_eq!(
        queue.packages[2].note,
        "one issue: no other buildable issue of its domain in this stage and wave"
    );
}

#[test]
fn bundle_slices_stay_alone_domains_bundle_family_first() {
    let mut issues: Vec<Issue> = (1..=6)
        .map(|number| issue(number, &["ready", "domain:ui", "wave:2"]))
        .collect();
    issues[5].parent = Some(99);
    issues[0].parent = Some(99);
    issues.push(issue(7, &["prio:niedrig", "domain:ui", "wave:2"]));
    issues.push(issue(8, &["ready", "domain:ui", "wave:3"]));
    issues.push(issue(9, &["ready", "domain:ai", "wave:2"]));
    issues.push(issue(10, &["ready", "domain:ui", "bundle:wiki", "wave:2"]));
    issues.push(issue(11, &["ready", "domain:ui", "bundle:chat", "wave:2"]));
    issues.push(issue(12, &["ready", "domain:ai", "domain:ui", "wave:2"]));
    let queue = build_queue(&snapshot(issues, vec![]));
    assert_eq!(queue.packages[0].issues, vec![1, 6, 2, 3]);
    assert_eq!(queue.packages[0].note, "bundled by a shared domain label");
    assert_eq!(queue.packages[1].issues, vec![4, 5, 12]);
    // The low priority label no longer orders new work: 7 (domain:ui, alone
    // after the full ui package) comes by its ID before 9.
    assert_eq!(queue.packages[2].issues, vec![7]);
    assert_eq!(queue.buildable.iter().filter(|entry| entry.bundle.is_some()).count(), 2);
}

#[test]
fn a_parent_with_all_children_closed_is_its_own_closing_package() {
    let mut parent = issue(1, &["ready", "bundle:chat"]);
    parent.children = vec![Child {
        number: 5,
        closed: true,
    }];
    let queue = build_queue(&snapshot(vec![parent, issue(2, &["ready", "bundle:chat"])], vec![]));
    assert_eq!(queue.packages[0].issues, vec![1]);
    assert_eq!(
        queue.packages[0].note,
        "closing package of its parent: acceptance, cleanup, OKF"
    );
}

#[test]
fn the_context_pack_holds_decisions_acceptance_ids_pages_bundle_files_gates() {
    let mut work = issue(7, &["ready", "bundle:wiki"]);
    work.body = "### Requirement IDs\n\nWI-03, CHT-06 and x-1\n\n### Acceptance criteria\n\n- [ ] page renders\n\n#### detail\n\nmore\n\n### Test plan\n\nsee okf/ops/testing.md.\nchange crates/bundles/wiki/src/lib.rs."
        .to_owned();
    work.decisions =
        vec!["Geklärt: keep it small, okf/architecture/bundles.md\n\n---\n_Generated by [Claude Code](x)_".to_owned()];
    let mut data = snapshot(vec![work], vec![]);
    data.gates = vec![super::model::GateFile {
        file: "mutation-floors.txt".to_owned(),
        lines: vec!["crates/bundles/wiki/src/lib.rs 90".to_owned(), "other 80".to_owned()],
    }];
    let queue = build_queue(&data);
    let text = &queue.contexts["issue-7"];
    let expected = "# Context pack issue-7\n\nNew pull request, proposed branch claude/issue-7-7; Part of #7.\n\n## Decisions (Geklärt)\n\n### #7\n\nGeklärt: keep it small, okf/architecture/bundles.md\n\n## Acceptance criteria\n\n### #7\n\n- [ ] page renders\n\n#### detail\n\nmore\n\n## Requirement IDs (okf/requirements/)\n\n- CHT-06\n- WI-03\n\n## OKF pages (paths only)\n\n- okf/architecture/bundles.md\n- okf/ops/testing.md\n\n## Bundle\n\n- `wiki`: `crates/bundles/wiki`\n- depends on `gitlab-sync`: public API only, declared in `Bundle::depends_on`\n\n## Files\n\n- `crates/bundles/wiki/src/lib.rs`\n\n## Gate lines\n\n- mutation-floors.txt: crates/bundles/wiki/src/lib.rs 90\n";
    assert_eq!(text, expected);
    assert_eq!(queue.packages[0].tokens, text.chars().count().div_ceil(4));
    assert_eq!(queue.packages[0].warning, None);
}

#[test]
fn a_pull_pack_lists_its_files_and_a_big_pack_warns() {
    let mut own = pull(3, "claude/x");
    own.draft = true;
    own.files = vec!["src/app.rs".to_owned()];
    let mut work = issue(8, &["prio:niedrig"]);
    work.decisions = vec!["Geklärt ".to_owned() + &"word ".repeat(2500)];
    work.geklaert = Some("2026-12-02T00:00:00Z".to_owned());
    let queue = build_queue(&snapshot(vec![work], vec![own]));
    let text = &queue.contexts["pr-3"];
    assert!(text.starts_with(
        "# Context pack pr-3\n\nPull request #3 (claude/x): finish it and mark it ready for review; closes no issue.\n"
    ));
    assert!(text.contains("## Files\n\n- `src/app.rs`\n"));
    let big = &queue.packages[1];
    assert_eq!(
        big.warning.as_deref(),
        Some(format!("context pack of about {} tokens, above the budget of 3000", big.tokens).as_str())
    );
    assert!(queue.contexts["issue-8"].contains("### #8\n\nGeklärt word"));
}

#[test]
fn the_core_lives_in_crates_core() {
    let queue = build_queue(&snapshot(vec![issue(3, &["ready", "bundle:core"])], vec![]));
    assert!(
        queue.contexts["issue-3"].contains("## Bundle\n\n- `core`: `crates/core`\n"),
        "{}",
        queue.contexts["issue-3"]
    );
}

#[test]
fn a_pack_without_decision_says_so() {
    let mut red = issue(4, &["blocks-ci"]);
    red.decisions = vec![];
    let queue = build_queue(&snapshot(vec![red], vec![]));
    assert!(queue.contexts["issue-4"].contains("### #4\n\n(no \"Geklärt\" comment)"));
}

#[test]
fn idle_lists_what_to_clarify_questions_and_stale_work() {
    let mut unclear = issue(1, &["ready"]);
    unclear.geklaert = None;
    let mut asked = issue(2, &["ready", "frage-owner"]);
    asked.body = "### Open decisions for the owner\n\n1. Exchange?\n   - a\n2. Rooms? (a) yes (b) no\n\n### Other\n\n3. not this".to_owned();
    let mut waiting = issue(3, &["ready", "bundle:chat"]);
    waiting.geklaert = Some("2026-12-07T00:00:00Z".to_owned());
    waiting.blocked_by = vec![9];
    let mut fresh = issue(4, &["ready", "bundle:wiki"]);
    fresh.geklaert = Some("2026-12-08T00:00:00Z".to_owned());
    fresh.blocked_by = vec![9];
    let mut forgotten = issue(5, &["in progress"]);
    forgotten.progress_since = Some("2026-12-01T00:00:00Z".to_owned());
    let mut working = issue(6, &["in progress"]);
    working.progress_since = Some("2026-12-01T00:00:00Z".to_owned());
    let mut recent = issue(7, &["in progress"]);
    recent.progress_since = Some("2026-12-09T00:00:00Z".to_owned());
    let mut data = snapshot(vec![unclear, asked, waiting, fresh, forgotten, working, recent], vec![]);
    data.branches = vec!["claude/thing-6".to_owned()];
    let queue = build_queue(&data);
    assert_eq!(queue.phase, Phase::Idle);
    assert_eq!(queue.next, None);
    assert_eq!(queue.to_clarify, vec![1]);
    assert_eq!(queue.questions.len(), 1);
    assert_eq!(queue.questions[0].start, "2. Rooms? (a) yes (b) no");
    assert_eq!(queue.stale.issues, vec![(3, 3)]);
    assert_eq!(queue.stale.progress, vec![(5, 9)]);
    assert_eq!((queue.builders.active, queue.builders.free), (2, 2));
}

#[test]
fn question_sections() {
    assert_eq!(question_of("## Offene Fragen\n1. a\n10. b"), Some("10. b".to_owned()));
    assert_eq!(question_of("## Open questions\n- a"), None);
    assert_eq!(question_of("nothing"), None);
    assert_eq!(
        question_of("## Open questions\n1. a\n2 b\n. c\n3.c"),
        Some("1. a".to_owned())
    );
    assert_eq!(
        question_of(&format!("# Open questions\n1. {}", "x".repeat(200))).map(|text| text.chars().count()),
        Some(160)
    );
    let mut given = issue(1, &["frage-owner"]);
    given.question = Some("stored".to_owned());
    given.body = "## Open questions\n1. body".to_owned();
    assert_eq!(build_queue(&snapshot(vec![given], vec![])).questions[0].start, "stored");
}

#[test]
fn same_snapshot_same_queue_and_markdown() {
    let mut pulls = vec![pull(3, "claude/x"), pull(2, "claude/y")];
    pulls[0].ci_gate = CiGate::Failure;
    let issues = vec![
        issue(1, &["ready", "bundle:chat"]),
        issue(5, &["ready", "bundle:wiki", "wave:1"]),
        issue(6, &["bundle:gitlab-sync"]),
    ];
    let data = snapshot(issues, pulls);
    let text = super::render::markdown(&build_queue(&data));
    assert_eq!(text, super::render::markdown(&build_queue(&data.clone())));
    let expected = "# Loop queue\n\nPhase: **build**\nOwn pull requests: 1 of 6\nBuilders: 0 of 4 (4 free)\nRecurring tasks due: 0\n\n## Packages\n\n\
1. PR #3 (own PR: open pull request: ci red); repair the red CI; pack `.loop/context/pr-3.md` (~22 tokens)\n\
2. new PR `claude/issue-1-1` (stage 3: ready, Geklärt, closes #1); one slice of bundle `chat`: one pull request; pack `.loop/context/issue-1.md` (~65 tokens)\n\n\
## Order of the buildable work\n\n- #1 Issue 1 (stage 3, wave 2, bundle chat: ready, Geklärt)\n\n\
## Own pull requests\n\n- #2 Pull 2: ready to merge\n- #3 Pull 3: ci red\n\n\
## Blocked\n\n- #5 Issue 5: needs #6 of bundle `gitlab-sync`\n\n\
## Stale\n\n- #1: ready with Geklärt for 8 days, no pull request\n- #5: ready with Geklärt for 8 days, no pull request\n";
    assert_eq!(text, expected);
    let json = serde_json::to_value(super::render::terse(&build_queue(&data))).unwrap();
    assert_eq!(json["phase"], "build");
    assert_eq!(json["packages"][1]["issues"][0], 1);
    assert!(json.get("buildable").is_none());
}

#[test]
fn markdown_lists_every_section() {
    let mut unclear = issue(1, &["ready"]);
    unclear.geklaert = None;
    let mut asked = issue(2, &["frage-owner"]);
    asked.question = Some("1. which?".to_owned());
    let mut stale = issue(3, &["ready", "bundle:board", "wave:1"]);
    stale.geklaert = Some("2026-12-01T00:00:00Z".to_owned());
    let mut forgotten = issue(4, &["in progress"]);
    forgotten.progress_since = Some("2026-12-01T00:00:00Z".to_owned());
    let late = issue(5, &["bundle:work-items", "wave:2"]);
    let mut pulls: Vec<Pull> = (6..=11)
        .map(|number| pull(number, &format!("claude/z{number}")))
        .collect();
    for draft in &mut pulls {
        draft.draft = true;
    }
    let text = super::render::markdown(&build_queue(&snapshot(
        vec![unclear, asked, stale, forgotten, late],
        pulls,
    )));
    for part in [
        "Phase: **build**",
        "Own pull requests: 6 of 6 (no room)",
        "## Order of the buildable work\n\n- #3 Issue 3 (stage 3, wave 1, bundle board: ready, Geklärt)",
        "## Clarify next (ready without Geklärt)\n\n#1\n",
        "## Questions for the owner\n\n- #2 Issue 2: 1. which?",
        "## Blocked\n\n- #1 Issue 1: no Geklärt",
        "## Wave inversions (fix the labels)\n\n- #3 (wave 1) needs #5 (wave 2)",
        "## Stale\n\n- #3: ready with Geklärt for 9 days, no pull request\n- #4: in progress for 9 days, no branch or pull request",
        "Builders: 0 of 4 (4 free)",
    ] {
        assert!(text.contains(part), "{part}\n---\n{text}");
    }
}

#[test]
fn pull_requests_that_need_work_never_hold_back_new_work() {
    let pulls: Vec<Pull> = (1..=4)
        .map(|number| {
            let mut red = pull(number, &format!("claude/p{number}"));
            red.ci_gate = CiGate::Failure;
            red
        })
        .collect();
    let issues: Vec<Issue> = [10, 11, 12, 13]
        .iter()
        .zip(["domain:ui", "domain:ai", "domain:mail", "domain:wiki"])
        .map(|(number, domain)| issue(*number, &["ready", domain]))
        .collect();
    let queue = build_queue(&snapshot(issues, pulls));
    let names: Vec<&str> = queue.packages.iter().map(|work| work.name.as_str()).collect();
    // Repairs take no package place; the cap of 6 own pull requests
    // still counts the 4 red ones, which leaves room for 2 new packages.
    assert_eq!(names, vec!["pr-1", "pr-2", "pr-3", "pr-4", "issue-10", "issue-11"]);
}

#[test]
fn a_follow_up_does_not_hold_back_a_dependent_bundle() {
    let mut core_follow_up = issue(1, &["follow-up", "bundle:core", "wave:1"]);
    core_follow_up.geklaert = None;
    let dependent = issue(2, &["ready", "bundle:gitlab-sync", "wave:1"]);
    let open_core = issue(3, &["ready", "bundle:core", "wave:1"]);
    let held = build_queue(&snapshot(
        vec![core_follow_up.clone(), dependent.clone(), open_core],
        vec![],
    ));
    assert!(
        held.blocked.iter().any(|entry| entry.number == 2),
        "an open core slice still holds it"
    );
    let free = build_queue(&snapshot(vec![core_follow_up, dependent], vec![]));
    assert!(free.buildable.iter().any(|entry| entry.number == Some(2)));
    assert!(free.blocked.iter().all(|entry| entry.number != 2));
}

fn recurring(task: &str, first_due: &str) -> super::model::Recurring {
    super::model::Recurring {
        task: task.to_owned(),
        every: 14,
        first_due: first_due.to_owned(),
        what: format!("Do {task}."),
        last_done: None,
    }
}

/// Six red own pull requests (no room for new feature work) and three
/// recurring tasks.
fn full_with_recurring() -> Snapshot {
    let pulls: Vec<Pull> = (6..=11)
        .map(|number| {
            let mut red = pull(number, &format!("claude/z{number}"));
            red.ci_gate = CiGate::Failure;
            red
        })
        .collect();
    let mut data = snapshot(vec![issue(1, &["ready", "bundle:chat"])], pulls);
    data.recurring = vec![
        recurring("later", "2026-12-11"),
        recurring("audit", "2026-12-09"),
        recurring("deps", "2026-12-10"),
    ];
    data
}

#[test]
fn due_recurring_tasks_come_one_per_run_without_a_build_slot() {
    let queue = build_queue(&full_with_recurring());
    let order: Vec<&str> = queue.buildable.iter().map(|entry| entry.key.as_str()).collect();
    assert_eq!(order, vec!["audit", "deps", "1"]);
    assert_eq!(queue.phase, Phase::Build);
    let new_work: Vec<_> = queue
        .packages
        .iter()
        .filter(|work| !work.name.starts_with("pr-"))
        .collect();
    assert_eq!(new_work.len(), 1, "repairs aside, only the audit");
    let work = new_work[0];
    assert_eq!(work.name, "recurring-audit");
    assert_eq!(work.branch.as_deref(), Some("claude/recurring-audit"));
    assert_eq!(work.stage, Some(2));
    assert_eq!(work.note, "no issue: recurring task (okf/ops/recurring.md)");
    assert!(queue.contexts["recurring-audit"].contains("- What: Do audit."));
}

#[test]
fn recurring_tasks_in_markdown_and_json() {
    let queue = build_queue(&full_with_recurring());
    let text = super::render::markdown(&queue);
    assert!(text.contains("\nRecurring tasks due: 2\n"));
    assert!(text.contains(
        "## Recurring tasks (okf/ops/recurring.md)\n\n- audit (due 2026-12-09): due, 1 days overdue\n\
- deps (due 2026-12-10): due today\n- later (due 2026-12-11): next in 1 days\n"
    ));
    let json = serde_json::to_value(super::render::terse(&queue)).unwrap();
    assert_eq!(json["recurring"][0]["task"], "audit");
}

#[test]
fn a_recurring_task_with_an_open_pull_request_is_in_progress() {
    let mut data = full_with_recurring();
    data.pulls.push(pull(12, "claude/recurring-audit"));
    let queue = build_queue(&data);
    assert_eq!(queue.packages[0].name, "recurring-deps");
    assert!(super::render::markdown(&queue).contains("- audit (due 2026-12-09): in progress, PR #12\n"));
}

#[test]
fn a_recurring_task_ranks_with_high_priority_after_stage_one() {
    let mut data = snapshot(
        vec![
            issue(1, &["blocks-ci"]),
            issue(2, &["prio:hoch", "wave:2"]),
            issue(3, &["prio:hoch", "wave:1"]),
        ],
        vec![],
    );
    data.recurring = vec![recurring("audit", "2026-12-09")];
    let order: Vec<String> = build_queue(&data)
        .buildable
        .iter()
        .map(|entry| entry.key.clone())
        .collect();
    assert_eq!(order, vec!["1", "audit", "2", "3"]);
}

#[test]
fn a_due_recurring_task_comes_before_the_repairs_of_own_pull_requests() {
    let mut pulls: Vec<Pull> = (6..=10)
        .map(|number| pull(number, &format!("claude/z{number}")))
        .collect();
    for item in &mut pulls {
        item.ci_gate = CiGate::Failure;
    }
    let mut data = snapshot(vec![issue(1, &["bug", "domain:security"])], pulls);
    data.recurring = vec![recurring("audit", "2026-12-09"), recurring("deps", "2026-12-09")];
    let names: Vec<String> = build_queue(&data)
        .packages
        .iter()
        .map(|work| work.name.clone())
        .collect();
    assert_eq!(
        names,
        vec!["issue-1", "recurring-audit", "pr-6", "pr-7", "pr-8", "pr-9", "pr-10"]
    );
}

#[test]
fn the_pull_request_of_a_recurring_task_takes_no_build_slot() {
    let mut pulls = vec![pull(1, "claude/recurring-audit"), pull(2, "claude/x")];
    pulls[0].ci_gate = CiGate::Failure;
    pulls[1].ci_gate = CiGate::Failure;
    let queue = build_queue(&snapshot(vec![], pulls));
    assert_eq!(queue.pulls.owned, 1);
}

/// The owner's five levels for new work (okf/ops/way-of-working.md), each
/// deciding only on a tie of the one before.
#[test]
fn new_work_goes_by_main_task_blocks_building_size_id() {
    let with_boxes = |number: u64, boxes: usize, labels: &[&str]| {
        let mut item = issue(number, labels);
        item.body = "- [ ] a\n".repeat(boxes);
        item
    };
    let mut blocked = issue(9, &["ready", "bundle:chat"]);
    blocked.blocked_by = vec![5];
    let mut busy = issue(8, &["ready", "bundle:wiki", "status: in arbeit"]);
    busy.title = "being built".to_owned();
    let data = snapshot(
        vec![
            with_boxes(1, 0, &["ready", "gespräch"]),
            {
                let mut checked = issue(2, &["ready"]);
                checked.body = "- [x] done\n  - [X] done\n- [ ] open\n- not a box\n".to_owned();
                checked
            },
            with_boxes(3, 1, &["ready"]),
            with_boxes(4, 5, &["ready", "bundle:wiki"]),
            with_boxes(5, 9, &["ready"]),
            with_boxes(6, 1, &["ready", "prio:niedrig"]),
            blocked,
            busy,
        ],
        vec![],
    );
    // 5 blocks 9; 4 is of the system being built (8 is in work); then the
    // smallest (3 and 6 with one box: the ID), then 2; the conversation last.
    assert_eq!(order_of(&data), vec!["5", "4", "3", "6", "2", "1"]);
    let entries = build_queue(&data).buildable;
    let two = entries.iter().find(|entry| entry.number == Some(2)).expect("issue 2");
    assert_eq!(two.rank.size, 3, "open and checked boxes count, in any case of x");
    let in_work = issue(30, &["status: in arbeit"]);
    assert!(super::labels::has(&in_work, "in progress"));
    assert!(!super::labels::has(&in_work, "ready"));
    assert!(!super::labels::has(&issue(31, &["ready"]), "in progress"));
}

/// While the full run is red, the loop starts nothing new: only stage 1 and
/// the repairs of own pull requests (okf/ops/way-of-working.md).
#[test]
fn a_red_full_run_starts_nothing_new() {
    let mut failing = pull(3, "claude/z3");
    failing.ci_gate = CiGate::Failure;
    let mut data = snapshot(
        vec![issue(1, &["ready"]), issue(2, &["bug", "domain:security"])],
        vec![failing],
    );
    data.recurring = vec![recurring("audit", "2026-12-09")];
    let names = |data: &Snapshot| -> Vec<String> {
        build_queue(data)
            .packages
            .iter()
            .map(|work| work.name.clone())
            .collect()
    };
    assert_eq!(names(&data), vec!["issue-2", "recurring-audit", "pr-3", "issue-1"]);
    data.nightly = vec![Nightly {
        workflow: "mutation.yml".to_owned(),
        conclusion: Conclusion::Failure,
        url: "u".to_owned(),
    }];
    assert_eq!(names(&data), vec!["nightly-mutation", "issue-2", "pr-3"]);
    data.nightly.clear();
    data.issues.push(issue(4, &["blocks-ci"]));
    assert_eq!(names(&data), vec!["issue-4", "issue-2", "pr-3"]);
    // Someone builds the fix: main is still red, so still nothing new.
    data.issues[2].labels.push("status: in arbeit".to_owned());
    assert_eq!(names(&data), vec!["issue-2", "pr-3"]);
}

/// New packages never exceed the free builders; repairs still go out (#612).
#[test]
fn new_work_stays_within_the_free_builders() {
    let mut issues: Vec<Issue> = (1..=3).map(|number| issue(number, &["ready", "in progress"])).collect();
    issues.extend((10..=14).map(|number| issue(number, &["ready", &format!("domain:d{number}")])));
    issues.push(issue(20, &["bug", "domain:security"]));
    let queue = build_queue(&snapshot(issues.clone(), vec![]));
    assert_eq!(queue.builders.free, 1);
    let names: Vec<&str> = queue.packages.iter().map(|work| work.name.as_str()).collect();
    assert_eq!(names, vec!["issue-20", "issue-10"]);
    issues.push(issue(4, &["status: in arbeit"]));
    let full = build_queue(&snapshot(issues, vec![]));
    assert_eq!(full.builders.free, 0, "status: in arbeit counts as in progress");
    let names: Vec<&str> = full.packages.iter().map(|work| work.name.as_str()).collect();
    assert_eq!(names, vec!["issue-20"]);
}

/// Only the queue's own branch names `claude/issue-<n>-…` name an issue by
/// their tail; "Part of #n" names one too (#612).
#[test]
fn branch_tails_name_issues_only_in_queue_branches() {
    let mut bump = pull(1, "claude/bump-node-24");
    assert!(named_by(&bump).is_empty());
    bump.branch = "claude/issue-24-24".to_owned();
    assert_eq!(named_by(&bump).into_iter().collect::<Vec<_>>(), vec![24]);
    let mut part = pull(2, "claude/project-thread-x");
    part.closes = vec![7];
    let taken = taken_by(&[part]);
    assert_eq!(taken.get(&7), Some(&vec![2]));
}

/// The owner's focus (label `fokus`, 2026-12-18: BI platform and chat for
/// release 1) comes right after the CI repairs, before security bugs, a due
/// recurring task and the five levels.
#[test]
fn the_focus_comes_right_after_the_ci_repairs() {
    let mut data = snapshot(
        vec![
            issue(1, &["ready"]),
            issue(2, &["bug", "domain:security"]),
            issue(3, &["blocks-ci"]),
            issue(4, &["ready", "fokus"]),
            issue(5, &["prio:hoch", "fokus"]),
            issue(6, &["prio:hoch"]),
        ],
        vec![],
    );
    data.recurring = vec![recurring("audit", "2026-12-09")];
    assert_eq!(order_of(&data), vec!["3", "4", "5", "2", "audit", "1", "6"]);
}

/// A red nightly holds back new work, but not the owner's focus; the CI
/// repair still comes first.
#[test]
fn the_focus_starts_also_while_the_nightly_is_red() {
    let data = snapshot(
        vec![
            issue(1, &["ready"]),
            issue(2, &["blocks-ci"]),
            issue(3, &["ready", "fokus"]),
        ],
        vec![],
    );
    let names: Vec<String> = build_queue(&data)
        .packages
        .iter()
        .map(|work| work.name.clone())
        .collect();
    assert_eq!(names, vec!["issue-2", "issue-3"]);
}

/// A child without its own `fokus` takes it from its parent, like priority.
#[test]
fn a_child_takes_the_focus_of_its_parent() {
    let mut parent = issue(1, &["fokus", "bundle:chat"]);
    parent.children = vec![Child {
        number: 2,
        closed: false,
    }];
    let mut child = issue(2, &["ready"]);
    child.parent = Some(1);
    let data = snapshot(vec![issue(3, &["bug", "domain:security"]), parent, child], vec![]);
    assert_eq!(order_of(&data), vec!["2", "3"]);
}

/// The owner's focus does not wait for open issues of the bundles it
/// depends on, but still for an explicit blocker and for "Geklärt".
#[test]
fn the_focus_does_not_wait_for_its_dependency_bundles() {
    let data = snapshot(
        vec![
            issue(1, &["ready", "bundle:board", "fokus"]),
            issue(2, &["bundle:work-items"]),
            issue(3, &["ready", "bundle:board"]),
        ],
        vec![],
    );
    assert_eq!(reasons_of(&data, 1), Vec::<String>::new());
    assert_eq!(reasons_of(&data, 3), vec!["needs #2 of bundle `work-items`"]);
    let mut blocked = issue(4, &["ready", "bundle:board", "fokus"]);
    blocked.blocked_by = vec![2];
    blocked.geklaert = None;
    let data = snapshot(vec![blocked, issue(2, &["bundle:work-items"])], vec![]);
    assert_eq!(reasons_of(&data, 4), vec!["blocked by #2", "no Geklärt"]);
}
