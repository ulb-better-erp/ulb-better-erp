---
type: Policy
title: Way of working taken over from Nova Polis
description: The owner's way of working of 2026-12-16 (from nova-polis), what already matched here, what changes, and the decisions taken to close the gaps.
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
  - id: owner-decide
    resource: project chat, 2026-12-16 14:29 UTC
    title: "Entscheidungen nicht beim Owner abwarten; Peter kann im Nachgang umentscheiden"
  - id: nova-polis
    resource: https://github.com/nova-imperium-game/nova-polis/pull/174
    title: "nova-polis okf/ops/way-of-working.md (binding text after the merge of PR 174)"
---

# Basis

* **[E]** This project works like Nova Polis ([owner-summary]). The binding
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
| One issue per file, links both ways | Issues per slice and per bundle, not per requirement; 37 IDs only in issues | One issue per requirement |
| Status only as label `in arbeit` / `abgenommen` / `abgelehnt` | Status `test` / `gap #n` in `acceptance.md`; labels `ready`, `in progress`, `in review` | Labels, status leaves the files |
| "Part of #N", never "Closes" | [How we work](/ops/workflow.md) says `Closes #n` | Check in CI |
| Everything discussed becomes a requirement; new wishes are not built at once | Partly (do not invent requirements) | Rule below |
| The specification is on `main` before it is built | Not checked | Check in the queue |

* **[D]** Group is the ID prefix in lower case (`WI-07` →
  `okf/requirements/wi/WI-07.md`). The file holds the requirement text and
  its criteria (`WI-07.1` …) from `acceptance.md`, nothing about status or
  scope. The issue number sits in the front matter key `x-ulb-issue`.
* **[D]** A check (`cargo xtask requirements`, job "Fragments and OKF log")
  fails when a requirement file names no issue, two files name the same
  issue, or a file carries a status word (`status` other than `draft`,
  `gap #`, `done`, `in arbeit`, `abgenommen`, `abgelehnt`).
* **[D]** `requirement-tests` keeps the `// req: WI-07.1` markers: a
  criterion of a requirement whose issue carries `abgenommen` must name a
  test. Until the split is merged, `acceptance.md` keeps working as today.
* **[D]** Slice and bundle issues stay as work packages. A pull request
  names its requirement issue with "Part of #N"; a slice issue is closed by
  its thread once its last pull request merged, a requirement issue only at
  acceptance.
* **[D]** `in arbeit` replaces `in progress` (same meaning, the queue reads
  both until the old one is gone). The thread that starts sets it; it is the
  claim against a second start.
* **[D]** A new wish from a talk with the owner becomes a requirement file
  and an issue in an `okf/`-only pull request; it is built when the queue
  offers it, not in the same thread.

# Pull requests and pipeline

| Rule (Nova Polis) | Here before | Change |
|---|---|---|
| Docs only in `okf/` pull requests, code only in code pull requests; `okf/` pull requests skip heavy jobs | Job "Detect changes" skips code jobs for docs-only; mixing allowed | Mixing becomes a CI failure |
| In the queue within 24 h of the first commit, else split; warning above 1,500 lines | Nothing | Check on the pull request |
| Auto-merge on green CI through the queue, no approval | Matches (owner, 2026-12-10) | none |
| No mutants on a pull request | Matches | none |
| The queue tests only the changed lines | The queue runs no mutants | `cargo mutants --in-diff` in the merge group |
| Full run daily at 0:13 (mutants, CodeQL, load with failover), by hand too | Mutants nightly 21:23 UTC; CodeQL on every pull request and queue entry; load only as smoke and as recurring task | One nightly at 0:13 Berlin |
| Release only after a green full run; red opens an issue | Release pull request runs its own mutation run; red night opens an issue | Release refused unless the last nightly is green |
| Ratchets on cost per request, run time, runner minutes | Image, bundle and memory budgets; mutation shard time | Three new ratchets |
| Images only from GHCR, not Docker Hub | No Docker Hub since PR 431, but `mirror.gcr.io` and one `docker.io` exception | Mirror to `ghcr.io` |
| Patch and minor automatically, grouped, through the queue; major by hand | Renovate merges nothing | `automerge` for patch and minor |

* **[D]** Docs and code apart: a pull request that changes `okf/` and also
  files outside `okf/`, `changes/` and the issue and pull request templates
  fails, except a release pull request and a change of `AGENTS.md` alone.
  A code pull request still adds its `okf/log` entry in a separate `okf/`
  pull request.
* **[D]** 24 hours count from the author date of the oldest commit of the
  pull request to the first green CI Gate run with auto-merge on; waiting
  in the queue does not count. The check runs on `pull_request` only;
  lock files, `okf/` and generated fixtures do not count towards 1,500
  lines, which is only a warning.
* **[D]** Changed-line mutants: the merge group runs `cargo mutants
  --in-diff` against its base with the test selection of the nightly; a
  missed mutant fails the entry. Time limit as the nightly shards.
* **[D]** The nightly starts at 0:13 Europe/Berlin: crons `13 22 * * *` and
  `13 23 * * *`, the run goes on only when the Berlin hour is 0. It runs
  the mutants (Saturday without selection, as today), CodeQL and the load
  run. CodeQL leaves pull requests and the queue. Failover is part of the
  load run once the HA setup ([deployment](/ops/deployment.md)) exists;
  until then the load run checks the single server and the failover step is
  marked **[U]**.
* **[D]** Release: the release workflow refuses unless the newest completed
  scheduled nightly on `main` is green and no nightly issue is open; the
  mutation run of the release pull request is dropped.
* **[D]** Cost per request is the median server time and the median number
  of database queries per request of the nightly load run; run time is the
  wall clock of the CI Gate; runner minutes are the sum over the jobs of one
  pull request run. Each is a number in `budgets.json` that may only fall;
  raising it needs the label `owner-review`.
* **[D]** Images: the nightly copies every external image pinned in the
  repository to `ghcr.io/ulb-better-erp/mirror/…` (same digest);
  `tests/image_sources.rs` then accepts only `ghcr.io`.
* **[D]** Renovate: patch and minor at 1.0 and above with
  `automerge: true`, `platformAutomerge: true` (through the queue), grouped
  per manager; a minor below 1.0 (laravel-rust) and every major wait for the
  owner's tick; security updates do not wait for a group.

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

* **[E]** Every 2 hours a work loop with at most 4 building threads from
  `cargo xtask queue`; while the nightly is red it starts no new thread
  ([owner-summary]). The queue already puts a red nightly into stage 1
  ([queue](/ops/queue.md)).
* **[E]** Nightly at 3:30 an Opus review, security and quality apart: every
  newly merged pull request on its own, plus one call only on the interplay
  of the changes, with summaries and interfaces ([owner-summary]).
* **[E]** Weekly Fable pattern analysis: security on Thursday, quality on
  Monday. It only opens issues ([owner-summary]).
* **[E]** The existing code is reviewed once, separately ([owner-summary]).
* **[D]** The recurring tasks `security-audit` and `conflict-patterns`
  ([recurring](/ops/recurring.md)) are replaced by these runs; the other
  rows stay.

# Acceptance

* **[E]** Done means accepted, not only green tests; acceptance includes
  bot test rounds with a report ([owner-summary]).
* **[D]** A bot test round drives the preview headless
  ([headless UX](/ai-control/ux-standards.md), `npm --prefix e2e run ui`)
  along the requirement's click paths and criteria and posts a report on
  the requirement issue (steps, findings, screenshots, commit). When it
  passes, the coordinator sets `abgenommen` and closes the issue; the
  owner can reopen it. A failed round leaves a failing test and a new
  "Part of #N" pull request.

# Owner and coordinator

Things no thread can do:

* Create the three appointments (work loop every 2 h, review 3:30, Fable
  weekly Thursday and Monday) and the one-off review of existing code.
* Start threads with the model roles above.
* Turn on "Allow auto-merge" for Renovate (already on for the queue) and
  give the Renovate app the merge queue.
