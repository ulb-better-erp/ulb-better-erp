---
type: Policy
title: Recurring appointments
description: The scheduled runs of the way of working (work loop, nightly review, pattern analysis, bot test round, one-off review), their times, inputs and outputs.
tags: [process, loop, review, recurring, acceptance]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-16T23:55:00Z }
sources:
  - id: owner-update
    resource: project thread "Adopt Nova Polis way of working", 2026-12-16 23:09 UTC
    title: "Änderungen an der Arbeitsweise (Stand 2026-12-16), bitte übernehmen"
  - id: owner-go
    resource: project chat, 2026-12-16 23:12 UTC
    title: "Umsetzen."
  - id: owner-decide
    resource: project chat, 2026-12-16 14:29 UTC
    title: "Entscheidungen nicht beim Owner abwarten; Peter kann im Nachgang umentscheiden"
---

# Basis

* **[E]** Recurring runs are appointments that plan themselves again: a
  work loop every 2 hours with at most 4 building threads, an Opus review
  every night at 3:30, security and quality apart, a weekly Fable pattern
  analysis of the nightly reviews (security Thursday, quality Monday) that
  only opens issues, a weekly bot test round reported as a `testrunde`
  issue, and a one-off review of the existing code whose findings become
  issues ([owner-update], [owner-go]). The rules behind them are in
  [way of working](/ops/way-of-working.md).
* **[D]** The appointments are scheduled tasks of the Claude project, not
  repository workflows: they need threads, models and judgement that a
  GitHub runner does not have. All times are Europe/Berlin.
* **[D]** Every appointment fires into one standing thread of the project
  ("Set up recurring work loop and reviews"). That thread runs the reviews
  itself with subagents of the named model and asks the coordinator to
  start the building threads, so the coordinator's own context stays small
  ([owner-decide]).

# Appointments

| Appointment | When (Berlin) | Model | Output |
|---|---|---|---|
| Work loop | every 2 hours | the thread; builders Sonnet, tests and final check Opus | up to 4 new building threads |
| Nightly review | daily 3:30 | Opus subagents | issues `review: sicherheit` / `review: qualität`, report files |
| Pattern analysis, security | Thursday 5:07 | Fable subagent | issues `musteranalyse` + `review: sicherheit` |
| Pattern analysis, quality | Monday 5:07 | Fable subagent | issues `musteranalyse` + `review: qualität` |
| Bot test round | Wednesday 10:17 | the thread | one issue `testrunde`; `status: abgenommen` on passed requirements |
| One-off review of the existing code | once, 2026-12-17 | Opus subagents | issues `altbestand` + `review: …` |

# Work loop

* **[D]** On a fresh `main` the thread runs `cargo xtask queue --json`.
  Building threads that are working count against the 4; the free places
  are filled from the packages in the order the queue prints them, never by
  choice. A package already claimed (`status: in arbeit`, `in progress`, an
  open pull request of a thread) is skipped.
* **[D]** A claim whose "Part of #N" pull request merged, with no pull
  request open any more, holds no slot; the loop removes its label (#715
  makes the queue check it).
* **[E]** While the nightly is red only repair packages start
  ([owner-update]); the queue puts the red nightly into stage 1.
* **[D]** Each start names the model roles: Sonnet implements; an Opus
  subagent writes the red tests first and makes the final check with the
  skills `code-review` and `security-review` before the queue; a commit
  that changes an existing test carries `Test-change-approved-by:
  opus-review`.

# Nightly review

* **[D]** Scope: every pull request merged into `main` since the last
  review (state in the project file `reviews/state.json`; first run: the
  last 24 hours).
* **[D]** Per pull request two Opus calls, one for security and one for
  quality, each only on that diff. Then one Opus call per track only on the
  interplay of the night's changes, fed with the per-PR summaries and the
  changed interfaces (public functions and types, routes, migrations,
  extension points), not with whole diffs.
* **[D]** A finding becomes an issue only when it names a file and line
  and a way to show it (a failing test or a reproduction); duplicates of
  open issues get a comment instead. Security issues carry `bug` and
  `domain:security`, so the queue puts them into stage 1; quality issues
  carry `follow-up`. Both carry the `bundle:`/`system:` label of the code
  they name and point to the standing rule: the fix comes with a test for
  the whole class of error.
* **[D]** Every finding, also the dismissed ones, goes into the report
  files `reviews/<date>-security.md` and `reviews/<date>-quality.md` in the
  project files; the pattern analysis reads them.

# Pattern analysis

* **[E]** It only opens issues and repairs nothing ([owner-update]).
* **[D]** Input: the report files of the last 7 days of its track and the
  issues they opened. A pattern is the same class of error in at least two
  pull requests. Each pattern becomes one issue that proposes the generic
  test or CI check that would have caught all of its cases.

# Bot test round

* **[D]** As decided in [way of working](/ops/way-of-working.md#acceptance):
  the app is driven headless (`npm --prefix e2e run ui`) along the
  criteria of every requirement whose issue got a merged "Part of" pull
  request since the last round; one `testrunde` issue holds the report.
  A passed requirement gets `status: abgenommen` and is closed; a failed one
  stays open with a comment and a `follow-up` issue.

# One-off review of the existing code

* **[E]** Once, findings become issues ([owner-update]).
* **[D]** Split by area (core, each bundle crate, app glue in `src/`,
  frontend in `resources/`, CI and deployment), security and quality apart,
  same issue rules as the nightly review plus the label `altbestand`.
