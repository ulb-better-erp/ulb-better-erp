---
type: Research
title: UX standards for enterprise software and the gates built on them
description: Which usability standards and practices fit an internal enterprise platform, which rules tooling can check, the click-path walk, its budgets and what needs people.
tags: [ai-control, ux, usability, standards, iso-9241, iso-25010, click-paths, ci]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-14T23:00:00Z }
sources:
  - id: owner-2145
    resource: project thread "Measure UX with debug control interface", 2026-12-14 21:45 UTC (owner)
    title: "kriegen wir die usability und user experience auch gemessen anhand von standards und maximalen klickpfaden? ... ci gates mittels UX standards integrieren und dich dadurch vorwärts verbessern"
  - id: owner-2146
    resource: project chat, 2026-12-14 21:46 UTC (owner)
    title: "recherchiere gerne noch, was sich anbietet als standards und vorgehen und empfehlungen für enterprise software"
  - id: iso-9241-110
    resource: https://www.iso.org/standard/75258.html
    title: ISO 9241-110:2020 Ergonomics of human-system interaction - Interaction principles
  - id: iso-25010
    resource: https://standards.iteh.ai/catalog/standards/iso/8c5bd63e-9e67-4b55-90e3-8cb2b10a2030/iso-iec-25010-2023
    title: ISO/IEC 25010:2023 product quality model (usability renamed interaction capability)
  - id: iso-25023
    resource: https://standardsdevelopment.elot.gr/drafts/14462
    title: ISO/IEC DIS 25023:2026 measurement of system and software product quality (revision in progress)
  - id: en301549
    resource: https://www.deque.com/blog/en-301-549-v4-1-1-is-final-what-changed-what-it-means-and-what-you-should-do/
    title: EN 301 549 V4.1.1 final (WCAG 2.2 AA)
  - id: nng-3click
    resource: https://www.nngroup.com/articles/3-click-rule/
    title: Nielsen Norman Group - The 3-click rule is a myth; task success does not drop with more clicks
  - id: fiori
    resource: https://www.sap.com/design-system/fiori-design-web/v1-96/discover/sap-design-system/vision-and-mission/design-principles
    title: SAP Fiori design principles (role-based, coherent, simple) - an enterprise design system as reference
---

Markers: **[E]** owner, **[D]** Claude under the owner's delegation,
**[U]** unverified or not enforced yet. Researched 2026-12-14 for the
owner's question ([owner-2146]); the design-system standards (WCAG,
BITV, KERN, ARIA) are on [Standards](/design/standards.md) and not
repeated here.

# What fits an enterprise platform

| Standard or practice | What it gives | Status here |
|---|---|---|
| ISO 9241-11:2018 | Usability = effectiveness, efficiency, satisfaction in a context of use | definition (already on [Standards](/design/standards.md)) |
| ISO 9241-110:2020 ([iso-9241-110]) | Seven interaction principles: suitability for the task, self-descriptiveness, conformity with expectations, learnability, controllability, use-error robustness, user engagement | rule source of the checks below |
| ISO/IEC 25010:2023 ([iso-25010]) | Quality characteristic "interaction capability" (was usability): appropriateness recognizability, learnability, operability, user error protection, user engagement, inclusivity, user assistance, self-descriptiveness | names the quality the gates protect |
| ISO/IEC 25023 ([iso-25023]) | Measures for 25010 (e.g. operational consistency, message clarity, undo, input validity checking); a revision is a draft in 2026 | measures borrowed where tooling can count them; **[U]** re-check when the revision is published |
| ISO 9241-210 | Human-centred design process: context, requirements, design, evaluation with users, iterate | process reference; the tooling covers "evaluate" only between user tests |
| ISO/IEC 25062 (CIF) | Report format for summative usability tests with people | format for the first test with library staff **[U]** |
| EN 301 549 V4.1.1 / WCAG 2.2 AA / BITV NRW ([en301549]) | Accessibility, legally binding for the university | in force: axe in the browser scenarios, keyboard and design walks |
| Enterprise design systems (SAP Fiori [fiori], Microsoft Fluent, IBM Carbon) | Role-based start pages, consistency across apps, few steps for frequent tasks | reference for patterns, no rule binds to them |
| Click budgets | The "3-click rule" is a myth: people give up when the path is unclear, not after a count ([nng-3click]) | **[D]** no global 3-click limit; per task the optimal path is fixed and may not grow, and the deepest page is a ratchet |
| SUS, UMUX-Lite, SEQ | Satisfaction questionnaires | need people; no tool measures them, and the report says so |

# Rules the tooling checks [D]

From the click-path walk (`e2e/driver/clickpaths.ts`): a breadth-first
walk over the links a person can see and press, from the start page of
each walker, on the headless host ([Headless control](/ai-control/headless.md)).
Only links are pressed (a GET visit), never a button, so the walk changes
no data. A screen (component plus its control IDs without list keys) is
explored once, so a catalog with many entries costs one visit per kind.

| Rule | Principle | Report field | Budget |
|---|---|---|---|
| Shortest click path from the start page to every page | 9241-110 suitability for the task; 25010 operability | `maxClickDepth`, per page in the report | ratchet |
| Every page component is reachable by clicks or by an active scenario | 25010 appropriateness recognizability | `notReached`, a page each with its reason | named list, only shrinks |
| Every page component is the goal (`expect.page`) of an active task scenario | 9241-110 suitability for the task | `pagesWithoutTask`, a page each with its issue | named list, only shrinks |
| A signed-in page without a visible link to the start page | 9241-110 controllability | `withoutWayHome` | 0 |
| A control on both sides of a press to another page changes its label or target (the pressed one may change: a "new" badge) | 9241-110 conformity with user expectations; 25023 operational consistency | `inconsistentLabels` | 0 |
| A page without its own title | 9241-110 self-descriptiveness | `untitled` | 0 |
| A state with no enabled, visible action and no message | 9241-110 controllability | `deadEnds` | 0 |
| A link that is refused or ends on the error page | 9241-110 use-error robustness | `brokenLinks` | 0 |
| Console errors or HTTP 5xx on the way | 25010 reliability of the interaction | `problems` | 0 |
| Steps of each task (scenario `optimalSteps`), active and pending | 9241-110 suitability for the task | `taskSteps.<scenario>` | per task, ratchet |

Earlier rules stay where they are: disabled only with a reason (AIC-02,
self-descriptiveness), field errors at the field (DS-FRM-02, use-error
robustness), task success, step efficiency, lostness, KLM, CWV, axe and
server latency per scenario ([UX metrics](/ai-control/ux-metrics.md)),
no jargon (UX-04).

Requirements served: UX-01 (as simple as Businessmap: few steps per task),
UX-05 (switch quickly between artifacts: shallow click depth). **[U]** The
requirement tags of the acceptance list (`@UX-01.1:<fingerprint>` in a
Playwright title, [acceptance](/requirements/acceptance.md)) can name
UX-01 and UX-05 on `clickpaths.spec.ts` once their criteria ask for the
walk.

# Budgets and ratchet

`e2e/clickpath-budgets.json`, lower is better for every value. First
values from the walk on demo data, 2026-12-15 on main after release
26.12.1 (walkers: guest, a fresh staff account, admin, anna.weber,
ben.schulz): 23 pages, deepest 4 clicks (`references/Show`, editing the
links of a ticket: space, desk, ticket, links), 3 page components not
reached by a click (`Search` - a form, not a link; `v4/Index`;
`zones/SecondFactor` - V3 only). Every other count is 0. A page that
becomes reachable can raise the depth: an unreachable page counts as
worse than any depth, so such a change may raise `maxClickDepth` while
`notReached` falls (**[U]** needs the owner's OK under the ratchet).

Since 2026-12-18 (#778) both lists of exceptions name their pages, so a
new page cannot hide behind a count: `notReached` holds the pages no link
and no active scenario reaches, each with its reason, and
`pagesWithoutTask` the pages that are the goal of no active scenario yet,
each with the issue that writes one. A page that is not in the list and
not reached fails, a listed page that is reached again is a stale line,
and a page new in either list counts as a looser budget against the base
branch. A new page (BI, connections, chat, ...) therefore comes with a
link and a scenario for its task (found at once: the metrics report
pages of #772). On 2026-12-18 the walk on demo data reached 35 of 39
pages; 18 pages are the goal of an active scenario, 19 wait for theirs
under #778, and `v4/Index` has no link yet (#780). The scenario run test
gets 60 s plus 10 s per scenario, so more scenarios do not time it out.

CI (E2E job, step "Click paths on demo data"): a fresh database with
`demo:seed`, the walk, the report in the job summary; the step fails on a
broken budget and on a budget looser than on the base branch. Loosening
needs the owner, as for coverage floors. A new scenario needs its
`taskSteps` line, a removed one loses it, and every page is the goal of
an active scenario or listed (`clickpaths.spec.ts`, Playwright job).

# Not measurable by tooling

Satisfaction, learnability over time, trust and whether a label means
the right thing to a librarian need people (ISO 9241-210 evaluation with
users, reported as ISO/IEC 25062). **[U]** No user test is planned yet.
