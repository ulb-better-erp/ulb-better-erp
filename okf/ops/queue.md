---
type: Policy
title: Work queue
description: cargo xtask queue - what the threads build next and in which order, from GitHub and the bundle graph; the labels it reads.
tags: [process, loop, issues, priorities, bundles]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:20:00Z }
sources:
  - id: ref
    resource: https://github.com/nova-imperium-game/nova-imperium/tree/aef2f4dd/scripts
    title: Reference project nova-imperium, loop-queue.ts, loop-packages.ts, loop-context.ts (reference #697)
  - id: owner-2026-12-08
    resource: project thread, 2026-12-08 16:48 UTC
    title: "Owner: tooling that deterministically tells the threads what to build next, prioritised; \"Das machst du\""
---

# Decisions

* **[E]** A tool decides deterministically what is built next, with
  priorities (owner, 2026-12-08 16:48 UTC).
* **[D]** Claude sets the priorities (owner: "Das machst du"); the owner
  overrides them at any time by changing the labels below.
* **[V]** Port of `pnpm loop:queue` of the reference ([ref]) to Rust:
  `cargo xtask queue` (`crates/xtask/src/queue/`). As in the reference,
  the order is a rule in code with a test, never prose: if the order is
  wrong, change the code and its test. The table below explains the code;
  where they differ, the code and its tests win.
* **[V]** Same snapshot, same answer: the queue is a pure function of one
  snapshot (GitHub, `okf/architecture/bundles.md`, `mutation-floors.txt`,
  the recurring tasks of `okf/ops/recurring.md` with their done records in
  `okf/log/`, the time of the read). `--save-snapshot` writes it, `--snapshot` replays it.

# Use

```
cargo xtask queue                  # Markdown for the coordinator; writes .loop/context/*.md
cargo xtask queue --json           # terse JSON: phase, packages, pull requests, questions
cargo xtask queue --no-write --snapshot snap.json   # replay without GitHub
```

Needs `gh` signed in. Output: the **phase** (`build` or `idle`), at most
**four packages** (one package is one pull request) and a **context pack**
per package in `.loop/context/<package>.md` (git-ignored): the "Geklärt"
decisions, the acceptance criteria, requirement IDs, OKF paths, the bundle
crate and its dependencies, the files named and their mutation-floor lines.
Nothing else from issues or comments goes into a pack.

# Labels it reads

| Label | Meaning for the queue |
|---|---|
| `bundle:<key>` | **[V]** The bundle of the issue, a key of the table "Feature bundles" in [bundles](/architecture/bundles.md) or `core`. At most one. |
| `wave:<1-9>` | **[D]** Priority wave. Without the label: the build-order step of its bundle in [bundles](/architecture/bundles.md); without a bundle: 9. Lower is earlier. |
| `prio:hoch`, `prio:niedrig` | Stage 2, stage 4 (as reference). |
| `fokus` | **[E]** The owner's focus (2026-12-18: BI platform and chat for release 1): right after the CI repairs, also while the nightly is red, without waiting for open issues of the bundles it depends on. Inherited like `prio:`. |
| `blocks-ci`, `bug` + `domain:security` | Stage 1: starts without "Geklärt" (as reference). |
| `ready` | Stage 3: needs "Geklärt". |
| `follow-up` | Stage 4, without "Geklärt" (as reference). |
| `frage-owner`, `in progress`, `status: in arbeit`, `in review`, `status: abnahme` | Not buildable; `status: in arbeit` counts as `in progress`, which it replaces; `status: abnahme` = built, only the acceptance is left **[D]** (2026-12-23, #1091). |
| `gespräch` | **[D]** A requirement from a conversation with the owner: level 1 puts it after the main task. |
| `idea`, `in discussion` | Work for later: does not hold back other bundles. |

A sub-issue without its own priority, bundle or wave label takes its
parent's. "Geklärt" is a comment of the owner's account that starts with
"Geklärt", "Clarified" or "Owner decision"; under the delegation of
2026-12-08 Claude writes it with that account **[D]**.

# Order (explained; the code decides)

**[E]** Since 2026-12-17 new work follows the owner's five levels
([way of working](/ops/way-of-working.md)), each deciding only on a tie of
the one before: 1 main task before `gespräch`, 2 how many open issues it
blocks, 3 its bundle is being built (an issue of it in progress or named by
an open pull request), 4 smallest first (checkboxes of the description), 5
the issue number. Repairs (stage 1) and one due recurring task stay first.
While a nightly is red or any `blocks-ci` issue is open, nothing new is
offered, only stage 1 and repairs of own pull requests; new packages never
exceed the free builders. Tests `new_work_goes_by_main_task_blocks_building_size_id`,
`a_red_full_run_starts_nothing_new`, `new_work_stays_within_the_free_builders`
in `crates/xtask/src/queue/tests.rs`. A pull request names an issue with
"Part of #n" (or the older "Closes #n"), whole words only; a branch tail
`-n` counts only for `claude/issue-<n>-…`. The stages below still decide
what is buildable (`ready` needs "Geklärt"); `wave:`, `prio:` and the
"Geklärt" date no longer order new work.

**[E]** Since 2026-12-18 the owner's focus (label `fokus`) comes first
after the CI repairs (red nightly, `blocks-ci`): before security bugs, a due
recurring task and the five levels, and it is offered also while the
nightly is red. A focus issue waits only for its own blockers ("blocked
by"), its children and "Geklärt", not for open issues of the bundles it
depends on. The owner: "setze einen fokus auf die BI plattform
funktionalität und den chat … mach das jetzt erstmal fertig, priorisiere
das." Tests `the_focus_comes_right_after_the_ci_repairs`,
`the_focus_starts_also_while_the_nightly_is_red`,
`a_child_takes_the_focus_of_its_parent` and
`the_focus_does_not_wait_for_its_dependency_bundles` (PR 757).

Before 2026-12-17:

1. Stage: 1 red nightly run, `blocks-ci`, security bug; 2 `prio:hoch`,
   due [recurring task](/ops/recurring.md) (wave 1);
   3 `ready`; 4 `prio:niedrig`, `follow-up`.
2. Within stage 1: red CI before security bugs.
   A red nightly run is the last completed run on `main` of `mutation.yml`
   or `dependencies.yml`, scheduled or started by hand, whichever is newer
   **[D]** (2026-12-11): a run by hand that checks a fix clears the entry
   without waiting for the next night. A run whose only failed jobs wait for
   the owner (`OWNER_JOBS` in `crates/xtask/src/queue/owner_waits.rs`, each
   with its open `frage-owner` issue) is not red **[D]** (2026-12-23, #1091). Tests
   `a_run_by_hand_after_the_scheduled_night_is_the_newer_word` and
   `every_nightly_workflow_exists_and_runs_on_a_schedule` in
   `crates/xtask/src/queue/github.rs`.
3. **Wave**, lower first **[D]**.
4. Children of a started parent first; then the oldest "Geklärt"; then the
   lowest number.

Packages: stage 1 first (may exceed the limit of own pull requests by one),
then one due recurring task ([recurring tasks](/ops/recurring.md); stage 2,
wave 1, no build slot), then own pull requests that need work (draft, conflict, red CI, behind
`main`, no CI), then new work. At most 6 own pull requests open (**[D]**:
four build threads plus infrastructure work, from the owner's four parallel
threads, 2026-12-08), 4 packages, 4 issues per package (reference value
[V]), 4 builders (owner, 2026-12-08). **[D]** An own pull request labelled
`infrastructure` (CI, tooling, docs) does not count toward the 6, so it never
takes a build slot; it is still listed and still gets repair packages
(from the owner's four build threads, 2026-12-08; the reference keeps
Renovate and design studies out of its count the same way).

**[D]** (from the owner's 2026-12-09 07:36 UTC remark that pull requests wait
on their own through the merge queue): only an own pull request that needs
work counts toward the 6; one that only waits for CI or the merge queue does
not. Repair packages of own pull requests take no package place: all of them
are listed, and new work still gets up to 4 packages. Same for the bundle
gate: a `follow-up` issue, like `idea` and `in discussion`, never holds back
a dependent bundle. Before this, four red own pull requests and core
follow-ups left the queue with no new work although builders were free.

# Bundle rules (new against the reference)

* **[D]** An issue of bundle X is not buildable while an open issue of a
  bundle that X depends on directly (table "Feature bundles") is in the
  same or an earlier wave, unless that issue is `idea` or `in discussion`,
  or is a parent with open children (its children count instead). The
  bundle graph thus orders the work without hand-kept "blocked by" links;
  native "blocked by" still applies on top.
* **[D]** A dependency issue in a later wave than its dependent does not
  hold it back, but the queue lists it under "Wave inversions": fix the
  labels.
* **[D]** Several slices of one bundle may be built at the same time when
  none waits for another (blocked-by links, sub-issue order through them);
  one run may propose several packages of one bundle. Overlap between pull
  requests is caught by the merge-conflict check of the CI. Derived from the
  owner's instruction of 2026-12-08 18:15 UTC to build the requirements in
  four parallel threads; it replaces the earlier [D] "one pull request per
  bundle at a time", which left three of four builders idle while the core
  bundle was busy.
* **[D]** A bundle slice is cut to one pull request, so it is never bundled
  with another issue. Issues without a bundle are bundled by a shared domain
  label, same stage and wave (reference).
* **[D]** The tool fails when the bundle page is broken: a missing table or
  column, a duplicate, a bundle outside the build order, an unknown
  dependency, a cycle, or a bundle placed before its dependency.

# Not ported

* **[U]** Release phases `tag` and `release`, retrospectives, Renovate
  packages and design studies of the reference: there is no release
  workflow and no Renovate here yet. They come with those.
