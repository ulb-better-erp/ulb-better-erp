---
type: Research
title: UX metrics for automated scenario runs
description: Which UX metrics the scenario tooling measures, their formulas, budgets and sources; what tooling cannot measure.
tags: [ai-control, ux, metrics, performance, accessibility]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T07:40:00Z }
sources:
  - id: cwv
    resource: https://web.dev/articles/defining-core-web-vitals-thresholds
    title: web.dev - How the Core Web Vitals thresholds were defined (LCP 2.5 s / 4 s, INP 200 ms / 500 ms, CLS 0.1 / 0.25, 75th percentile)
  - id: nng
    resource: https://www.nngroup.com/articles/usability-metrics/
    title: Nielsen Norman Group - Usability metrics (success, time, errors, satisfaction)
  - id: smith
    resource: "Smith, P. A. (1996): Towards a practical measure of hypertext usability. Interacting with Computers 8(4), 365-381"
    title: Lostness L = sqrt((N/S - 1)^2 + (R/N - 1)^2)
  - id: klm
    resource: "Card, Moran, Newell (1980): The keystroke-level model for user performance time with interactive systems. CACM 23(7)"
    title: KLM operator times
  - id: klm-forms
    resource: https://dl.ifip.org/IFIP-LNCS/hal-01501769v1
    title: Katsanos et al. (2013) - KLM Form Analyzer, automated KLM for web forms
  - id: axe
    resource: https://playwright.dev/docs/accessibility-testing
    title: Playwright - accessibility testing with @axe-core/playwright
---

Markers: **[D]** Claude under the owner's delegation, **[U]** unverified.
Budgets are **[D]** starting values; they ratchet tighter, loosening needs
the owner (like coverage floors, `okf/ops/ci.md`).

# Measured per scenario run (#192)

| Metric | Definition | Budget [D] | Source |
|---|---|---|---|
| Task success | scenario reaches its `expect` goal state; rate over runs | 100 % per scenario | [nng] |
| Step efficiency | optimal steps / actual steps (press + fill + navigate) | >= 1.0 for scripted, >= 0.8 for explored runs | [nng] ("optimal path") |
| Lostness | `L = sqrt((N/S - 1)^2 + (R/N - 1)^2)`; S = pages visited, N = distinct pages, R = minimum pages needed | < 0.4 | [smith]: < 0.4 not lost, > 0.5 lost |
| Dead ends | states with no enabled, visible action at all and no message | 0 | own rule (AIC-02) |
| Disabled without way forward | disabled actions whose reason names no step the user can take now [U] heuristic | reported, no budget yet | own rule |
| Errors | `role=alert` messages, HTTP 4xx/5xx, console errors per run | 0 unexpected | [nng] error rate |
| Time on task | wall time of the run, excluding think time | p75 per scenario, ratchet | [nng] |
| Predicted human time | KLM: K 0.28 s per key, P 1.1 s per point, B 0.1 s per click, H 0.4 s per hand switch, M 1.35 s per mental step | reported; compared across versions | [klm], [klm-forms] |
| LCP | Largest Contentful Paint, `web-vitals` in the test-env build | p75 <= 2.5 s | [cwv] |
| INP | Interaction to Next Paint | p75 <= 200 ms | [cwv] |
| CLS | Cumulative Layout Shift | p75 <= 0.1 | [cwv] |
| Accessibility | axe-core violations, tags WCAG 2.0-2.2 A/AA, after every step | 0 serious or critical | [axe] |
| Server latency | p95 of the app's document and XHR responses during the task (not the driver's own sign-in); requests in `slowOnPurpose` with a reason are left out of the p95 | <= 300 ms [D] (TKT-04 "ohne Ladezeiten") | own |

Notes:

* **[U]** Secondary sources claim Google will tighten the INP "good"
  threshold to 150 ms in 2026; no official web.dev or Chrome source was
  found on 2026-12-09. The budget stays 200 ms until one exists.
* CWV come from a headless browser on CI hardware: lab values, not field
  values. They compare versions with each other, not with the CrUX data
  of public sites.
* Under parallel runs (AIC-05) the same metrics are taken per run; the
  report shows how success and latency change with the number of parallel
  users. The 2,000-user load test stays #184 (goose, no browsers).

# Where it is enforced

* Formulas: `e2e/driver/metrics.ts`, unit tests `e2e/tests/metrics.spec.ts`
  (lostness examples, KLM, dead end, percentile, breaches, ratchet).
* Budgets: `e2e/ux-budgets.json`. E2E job step "UX scenarios and
  budgets": refuses a loosened budget or a new `slowOnPurpose` exception
  against the base branch, runs the active scenarios (`--parallel 4
  --repeat 2`), fails on a failed run or a broken budget, writes the
  report into the job summary and the `ux-report` artifact.
* **[D]** The driver presses and types with trusted input (Playwright's
  mouse and keyboard at the point the bridge gives). Script clicks are
  invisible to Event Timing, so INP would stay empty; a covered control
  is refused as `covered`. First finding of this rule, fixed in #192: the
  search button was screen-reader-only and could not be reached by a
  pointer.
* **[D]** LCP is measured on hard page loads only (Inertia visits do not
  start a new LCP); an unmeasured value breaks no budget and shows as "–".
* **[U]** Time on task has no budget yet; the report keeps the p75 per
  scenario for comparison between versions.

# Click paths and ISO 9241-110 rules

The walk over every link a person can click, its rules and budgets
(`e2e/clickpath-budgets.json`): [UX standards](/ai-control/ux-standards.md).
The scenarios also run without a browser ([Headless control](/ai-control/headless.md));
there the lab values and axe stay unmeasured.

# Not measurable by tooling

Satisfaction (SUS, SEQ), learnability and trust need people. The report
says so instead of guessing; KLM is a model, not a measurement of people.

# How conclusions become work (AIC-07)

A failed run, a broken budget or a serious/critical axe rule becomes a
finding with a stable fingerprint (failed run: scenario + step + code;
budget: scenario + metric; axe: page + rule), `e2e/driver/findings.ts`.
`npm --prefix e2e run scenarios -- --findings runs/<run> [--file]` lists
them; `--file` creates an issue labelled `ai-finding`, `follow-up`,
`domain:ui` per new fingerprint and comments on an open one that
reproduces again. **[D]** The tool never closes an issue; it prints "no
longer reproduced" and Claude closes after checking. Issue bodies hold
IDs, codes and numbers only, never app text (AC-Q5; test
`e2e/tests/findings.spec.ts` "no app text ever enters an issue body").
Claude then reads the report, adds the cause and the user story, and the
queue orders the issue.
