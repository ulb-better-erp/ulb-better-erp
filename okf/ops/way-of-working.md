---
type: Policy
title: Way of working taken over from Nova Polis
description: The owner's way of working of 2026-12-16 (from nova-polis), what already matched here, what changes, and the decisions that close the gaps.
tags: [process, rules, requirements, ci, release, recurring]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T23:50:00Z }
sources:
  - id: owner-summary
    resource: project thread "Adopt Nova Polis way of working", 2026-12-16 23:03 UTC
    title: "Hier ist unsere Arbeitsweise zum Übernehmen. Die verbindliche Fassung steht nach dem Merge von PR #174 in okf/ops/way-of-working.md im Repo nova-imperium-game/nova-polis."
  - id: owner-gaps
    resource: project thread "Adopt Nova Polis way of working", 2026-12-16 23:04 UTC
    title: "Finde Lösungen für jede Lücke, die du identifizierst"
  - id: owner-update
    resource: project thread "Adopt Nova Polis way of working", 2026-12-16 23:09 UTC
    title: "Änderungen an der Arbeitsweise (Stand 2026-12-16), bitte übernehmen"
  - id: owner-decide
    resource: project chat, 2026-12-16 14:29 UTC
    title: "Entscheidungen nicht beim Owner abwarten; Peter kann im Nachgang umentscheiden"
  - id: owner-pipeline
    resource: project thread "Measure pipeline health weekly", 2026-12-17 09:26 UTC
    title: "So viele Prüfungen wie möglich als deterministische Skripte, die lokal laufen ... Die KI (Koordinator) entscheidet selbst über Maßnahmen"
  - id: nova-polis
    resource: https://github.com/nova-imperium-game/nova-polis/pull/174
    title: "nova-polis okf/ops/way-of-working.md (binding text after the merge of PR 174)"
---

# Basis

* **[E]** This project works like Nova Polis ([owner-summary]); the
  owner's version of 2026-12-16 23:09 UTC ([owner-update]) wins where the
  two differ. The binding
  text is `okf/ops/way-of-working.md` of nova-polis ([nova-polis]); this page
  maps each of its rules to this repository: what already matched, what
  changes, and which check enforces it.
* **[E]** Open points are decided here on the basis of earlier decisions or
  the recommended option, recorded as **[D]**, and the owner may change them
  afterwards ([owner-decide], [owner-gaps]).
* Rules of this repository that Nova Polis lacks (shared files, central
  lists, demo data, hotfix, UX budgets) stay; they were handed back to Nova
  Polis as proposals ([owner-gaps]).

# Requirements

| Rule (Nova Polis) | Here before | Change |
|---|---|---|
| One file per requirement, `okf/requirements/<group>/<id>.md`, content only | One file `requirements/source-2026-12-08.md` with all requirements; criteria and their status in `requirements/acceptance.md` | Split, see below |
| One issue per file (labels `anforderung`, `system: X`), its first paragraph links the file, the file names the issue, the CI checks both | Issues per slice and per bundle, not per requirement; 37 IDs only in issues | One issue per requirement, check in CI |
| Status only on the issue: `status: in arbeit` / `status: abgenommen` / `status: abgelehnt` | Status `test` / `gap #n` in `acceptance.md`; labels `ready`, `in progress`, `in review` | Labels, status leaves the files |
| "Part of #N", never "Closes" | [How we work](/ops/workflow.md) says `Closes #n` | Check in CI |
| Everything discussed becomes a requirement; new wishes are not built at once | Partly (do not invent requirements) | Rule below |
| The specification is on `main` before it is built | Not checked | Check in the queue |
| Prioritisation by a deterministic script, five levels | `cargo xtask queue` is deterministic, but sorts by stage, wave and "Geklärt" | New order, see [Prioritisation](/ops/way-of-working.md#prioritisation) |

* **[D]** The 154 product requirements of the source are split, each with
  its issue (labels `anforderung`, `system: <bundle>` by ID prefix: GRD,
  RCH and UX to `core`, BRD `board`, WI `work-items`, CHT `chat`, ANF
  `requirements`, STK `stakeholder-portal`, SVC `service-catalog`, TKT
  `tickets`, AUT `automation`, STR `strategy-okr`, FLV `flight-levels`, KAD
  `cadences-calendar`, KAP `capacity`, KPI `metrics-reports`, CRM
  `customer-relations`). The four VOR entries are about the concept phase,
  not the product, and get no file. GRD-02 and GRD-05, which the owner
  replaced, have files and closed issues with `status: abgelehnt`. The
  owner's "Status: entschieden / geändert" line stays in the text: it is
  the state of his decision, not of the work.
* **[U]** Requirements of other pages (BI platform, flexible boards,
  software catalog, BI pipelines) and the IDs that live only in issues are
  not split yet.
* **[D]** Group is the ID prefix in lower case (`WI-07` →
  `okf/requirements/wi/WI-07.md`). The file holds the requirement text and
  its criteria (`WI-07.1` …) from `acceptance.md`, nothing about status or
  scope. The issue number sits in the front matter key `x-ulb-issue`.
* **[E]** Every requirement issue carries `anforderung` and one
  `system: X` label; its first paragraph links the file, the file names the
  issue, and the CI checks both ([owner-update]). **[D]** `X` is the bundle
  key (`system: tickets`); the existing `bundle:<key>` labels stay for the
  queue until it reads `system:`.
* **[D]** A check (`cargo xtask requirements`, job "Fragments and OKF log")
  fails when a requirement file names no issue, two files name the same
  issue, a file carries a status word (front matter `status` other than
  `draft`, or `gap #`, `in arbeit`, `abgenommen`, `abgelehnt` in the text),
  or, with a GitHub token, when the issue's first paragraph does not link
  the file or the issue lacks `anforderung`.
* **[D]** `requirement-tests` keeps the `// req: WI-07.1` markers. The
  criteria are copied into the requirement files; `acceptance.md` keeps its
  scope column and stays the input of `requirement-tests` until that check
  reads the files and the issue labels (a criterion of a requirement whose
  issue carries `status: abgenommen` must name a test); then the scope
  column goes.
* **[D]** Slice and bundle issues stay as work packages. A pull request
  names its requirement issue with "Part of #N"; a slice issue is closed by
  its thread once its last pull request merged, a requirement issue only at
  acceptance.
* **[D]** `status: in arbeit` replaces `in progress` (same meaning, the
  queue reads both until the old one is gone). The thread that starts sets
  it; it is the claim against a second start.
* **[E]** Everything discussed with the owner is only recorded as a
  requirement plus issue and not built at once; the main task comes first
  ([owner-update]). **[D]** The file of such a requirement carries
  `x-ulb-origin: conversation` and its issue the label `gespräch`, which
  the queue reads for level 1; the main task is release 1: the file of
  2026-12-08 (`source-2026-12-08`) and, since 2026-12-17, the [service
  lifecycle](/requirements/service-lifecycle.md) ([scope](/requirements/acceptance.md)).

# Prioritisation

* **[E]** A deterministic script orders the work, no free choice. Each level
  decides only on a tie of the one before: 1 the main task before
  requirements from conversations, 2 blocks other issues, 3 a system that is
  already being built, 4 smallest first, 5 ID. The work loop delegates the
  packages the script prints ([owner-update]).
* **[D]** The script is `cargo xtask queue`. Before the five levels stay the
  repairs it already puts first: a red `main` or nightly, `blocks-ci`,
  security bugs and own pull requests that need work. A red nightly stops
  new work ([owner-update]); repairs still go out.
* **[D]** The five levels read only data: 1 `x-ulb-origin` of the
  requirement files the issue names (an issue without one counts as main
  task when it names a requirement ID of the source file); 2 the number of
  open issues that name it as "blocked by" (GitHub sub-issue and
  dependency API, or "Blocked by #n" in their text); 3 its `system:` /
  `bundle:` label has an open pull request or an issue with
  `status: in arbeit`; 4 size is the number of acceptance criteria (the
  issue's checkboxes plus the criteria of its requirement files); 5 the
  issue number. `wave:`, `prio:` and the oldest "Geklärt" no longer order
  new work.

# Pull requests and pipeline

| Rule (Nova Polis) | Here before | Change |
|---|---|---|
| Docs only in `okf/` pull requests, code only in code pull requests; `okf/` pull requests skip heavy jobs | Job "Detect changes" skips code jobs for docs-only; mixing allowed | Mixing becomes a CI failure |
| In the queue within 24 h of the first commit, else split; warning above 1,500 lines | Nothing | Check on the pull request |
| Auto-merge on green CI through the queue, no approval | Matches (owner, 2026-12-10) | none |
| No mutants on a pull request | Matches | none |
| The queue tests only the changed lines | The queue runs no mutants | `cargo mutants --in-diff` in the merge group |
| Full run daily (mutants, CodeQL, load and failover run), by hand too | Mutants nightly 21:23 UTC; CodeQL on every pull request and queue entry; load only as smoke and as recurring task | One nightly at 0:13 Berlin |
| Release only after a green full run on the commit; red opens an issue and the loop starts nothing new | Release pull request runs its own mutation run; red night opens an issue | Release refused unless the last nightly is green |
| Ratchets on cost per request, run time, runner minutes (first text only) | Image, bundle and memory budgets; mutation shard time | Three new ratchets |
| Images only from GHCR, not Docker Hub | No Docker Hub since PR 431, but `mirror.gcr.io` and one `docker.io` exception | Mirror to `ghcr.io` |
| Patch and minor automatically, grouped, through the queue; major by hand | Renovate merges nothing | `automerge` for patch and minor |

* **[D]** Docs and code apart: a pull request that changes `okf/` and also
  files outside `okf/`, `changes/` and the issue and pull request templates
  fails, except a release pull request and a change of `AGENTS.md` alone.
  A code pull request still adds its `okf/log` entry in a separate `okf/`
  pull request.
* **[D]** Exception (2026-12-17, pipeline lane): the acceptance pages
  `okf/requirements/acceptance.md` and `acceptance-<area>.md` may change
  together with code. Their `test` / `gap #n` column is tracking data, not
  prose: `cargo xtask requirement-tests` fails a `gap` row that has a
  `// req:` test and a `test` row without one, so the row and its test can
  only land in the same pull request. Requirement files and every other
  `okf/` page stay docs-only. The exception goes away once
  `requirement-tests` reads the criteria from the requirement files and
  the issue `status:` labels instead of acceptance pages.
* **[D]** 24 hours count from the author date of the oldest commit of the
  pull request to the first green CI Gate run with auto-merge on; waiting
  in the queue does not count. The check runs on `pull_request` only;
  lock files, `okf/` and generated fixtures do not count towards 1,500
  lines, which is only a warning.
* **[D]** Changed-line mutants: the merge group runs `cargo mutants --in-diff`
  with the nightly's test selection; a missed mutant fails the entry. Map and
  shards stay below the queue's 60-minute check timeout (15 + 40, PR 712).
* **[D]** The nightly is `mutation.yml` at 23:13 UTC: 0:13 in Berlin in
  winter, 1:13 in summer (the time of the owner's first text). One cron
  instead of a Berlin clock check, because a skipped summer run would end
  green and hide a red night from the queue. It runs the mutants (Saturday
  without selection, as before) and CodeQL; a red CodeQL fails the night.
* **[D]** CodeQL still runs on pull requests and the queue. The owner
  dropped the code scanning rule of the ruleset `main` on 2026-12-18: the
  nightly's CodeQL uploads (`mutation.yml:analyze/…`) are configurations a
  pull request never produces, so the rule blocked every green pull
  request outside the merge queue. Taking CodeQL off pull requests is a
  separate step.
* **[E]** Since 2026-12-18 the owner's focus (label `fokus`, BI platform
  and chat for release 1) comes right after the CI repairs, also while the
  nightly is red ([queue](/ops/queue.md)).
* **[U]** The load run with failover is not part of the nightly yet: it
  needs a release build with demo data in the nightly and, for failover,
  the HA setup; until then the smoke in the job "E2E" and the recurring task
  `load-test` stay. Failover is part of the
  load run once the HA setup ([deployment](/ops/deployment.md)) exists;
  until then the load run checks the single server and the failover step is
  marked **[U]**.
* **[E]** A release only after a green full run on that commit; a red run
  opens an issue and the loop starts nothing new ([owner-update]).
  **[D]** The release workflow takes the commit of the newest green nightly
  on `main` (scheduled or by hand) and cuts the release pull request from
  it; it refuses while a nightly issue is open. The mutation run of the
  release pull request is dropped: the release pull request changes only
  `VERSION`, `CHANGELOG.md` and fragments, and a check keeps it that way.
* **[U]** Not built yet, waits for the nightly load run: cost per request
  is the median server time and the median number
  of database queries per request of the nightly load run; run time is the
  wall clock of the CI Gate; runner minutes are the sum over the jobs of one
  pull request run. Each is a number in `budgets.json` that may only fall;
  raising it needs the label `owner-review`.
* **[U]** Images: the nightly copies every external image pinned in the
  repository to `ghcr.io/ulb-better-erp/mirror/…` (same digest);
  `tests/image_sources.rs` then accepts only `ghcr.io`. Not built yet;
  until then `mirror.gcr.io` and the one `docker.io` exception of
  [image and Compose](/ops/docker.md) stay.
* **[D]** Renovate: patch and minor at 1.0 and above with
  `automerge: true`, `platformAutomerge: true` (through the queue), grouped
  per manager; a minor below 1.0 (laravel-rust) and every major wait for the
  owner's tick; security updates do not wait for a group.

# Pipeline health

* **[E]** As many checks as possible are deterministic scripts that run
  locally; no free judgement of the AI where a script can measure
  ([owner-pipeline]). This sharpens rule 1 of the
  [standing rules](/ops/standing-rules.md): a review by a model is the
  last resort, after the script that could have found the problem.
* **[E]** Run times are checked regularly by a script; the coordinator
  decides on its own which measures lower them, as far as possible
  without losing quality (split hotspot files, registers by folder scan,
  heavy jobs into the nightly), and records each decision as an OKF entry
  ([owner-pipeline]). **[D]** The script and the weekly issue are
  requirement [PIP-01](/requirements/pip/PIP-01.md); each measure is an
  `okf/log` entry of kind Decision naming the issue. **[U]** Until PIP-01
  is built, the measures follow the reports of `cargo xtask shared-files`
  and the CI job "Merge conflicts".

# Models

* **[E]** Sonnet implements; an Opus subagent writes the red tests first,
  and before the queue it makes the final check with the skills
  `code-review` and `security-review`. Tests change only with its approval
  ([owner-summary]).
* **[D]** The approval is recorded as the commit trailer
  `Test-change-approved-by: opus-review` on a commit that changes or deletes
  an existing test (adding tests needs none); a CI check fails such a commit
  without it. Model roles are set by the coordinator when it starts a
  thread.

# Recurring runs

Self-rescheduling appointments of the coordinator, not repository workflows.
Times, inputs and outputs: [appointments](/ops/appointments.md).

* **[E]** Every 2 hours a work loop with at most 4 building threads from
  `cargo xtask queue`; while the nightly is red it starts no new thread
  ([owner-summary]). The queue already puts a red nightly into stage 1
  ([queue](/ops/queue.md)).
* **[E]** Nightly at 3:30 an Opus review, security and quality apart: every
  newly merged pull request on its own, plus one call only on the interplay
  of the changes, with summaries and interfaces ([owner-summary]).
* **[E]** Weekly a Fable pattern analysis of the nightly reviews: security
  on Thursday, quality on Monday. It only opens issues and repairs nothing
  ([owner-update]).
* **[E]** The existing code is reviewed once; the findings become issues
  ([owner-update]).
* **[D]** The recurring tasks `security-audit` and `conflict-patterns`
  ([recurring](/ops/recurring.md)) are replaced by these runs; the other
  rows stay.

# Acceptance

* **[E]** Done means accepted, not only green tests. Weekly bot test
  rounds, each with a report as an issue labelled `testrunde`
  ([owner-update]).
* **[D]** The weekly round is a fourth appointment of the coordinator
  (Wednesday). It drives the preview headless
  ([headless UX](/ai-control/ux-standards.md), `npm --prefix e2e run ui`)
  along the click paths and criteria of every requirement whose issue has
  a merged "Part of" pull request since the last round, and opens one issue
  `testrunde` with the report (steps, findings, screenshots, commit), which
  links each requirement issue. A requirement that passed gets
  `status: abgenommen` from the coordinator and is closed; the owner can
  reopen it. A failure leaves a failing test and a new "Part of #N" pull
  request.

# Owner and coordinator

Things no thread can do:

* Create the appointments: work loop every 2 h, review 3:30, Fable weekly
  Thursday and Monday, bot test round weekly; and the one-off review of the
  existing code.
* Create the labels `anforderung`, `system: <key>` per bundle,
  `status: in arbeit`, `status: abgenommen`, `status: abgelehnt`,
  `testrunde` (a thread can do this through the API; done by this thread
  if allowed).
* Start threads with the model roles above.
* Turn on "Allow auto-merge" for Renovate (already on for the queue) and
  give the Renovate app the merge queue.
