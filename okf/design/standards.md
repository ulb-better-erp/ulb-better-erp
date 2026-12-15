---
type: Design
title: Standards behind the design system
description: Which norms and specifications the design system follows, which it uses as reference only, which it rejects, and why; versions and dates checked 2026-12-10.
tags: [ui, ux, design-system, standards, accessibility, wcag, bitv, en-301-549, tokens]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T01:00:00Z }
sources:
  - id: owner-1210
    resource: project chat, 2026-12-10 00:26 UTC (owner)
    title: "vor allem das Design-System-Dokument. Schau nach, welche Standards man nutzen kann."
  - id: req
    resource: /requirements/source-2026-12-08.md
    title: section 19 (BITV NRW / EN 301 549 -> WCAG 2.1 AA); gap G2 in /requirements/conflicts.md
  - id: wcag22
    resource: https://www.w3.org/TR/WCAG22/
    title: WCAG 2.2, W3C Recommendation (2023-10-05; also ISO/IEC 40500:2025)
  - id: en301549
    resource: https://www.deque.com/blog/en-301-549-v4-1-1-is-final-what-changed-what-it-means-and-what-you-should-do/
    title: EN 301 549 V4.1.1 published 2026-09-02, clause 9 = WCAG 2.2 AA; OJEU citation expected 2027-01-22
  - id: bitv
    resource: https://www.fernuni-hagen.de/barrierefrei/gestalten/richtlinien.shtml
    title: BITV 2.0, BITV NRW, BGG NRW, Ombudsstelle Barrierefreie IT NRW (NRW universities)
  - id: dtcg
    resource: https://www.w3.org/community/reports/design-tokens/CG-FINAL-format-20251028/
    title: Design Tokens Format Module 2025.10 (first stable version, 2025-10-28)
  - id: kern
    resource: https://www.hamburg.de/politik-und-verwaltung/behoerden/senatskanzlei/aktuelles/pressemeldungen/kern-ux-standard-wird-produkt-des-it-planungsrats-1192526
    title: KERN UX-Standard becomes a product of the IT-Planungsrat from 2027-01-01 (press release 2026-07-01)
  - id: kern-a11y
    resource: https://www.designsystem.gov.de/design-system/barrierefreiheit
    title: KERN 2.10.1 accessibility page (BITV 2.0 AA, EN 301 549 v3.2.1, DIN EN ISO 9241-161)
  - id: penpot
    resource: https://community.penpot.app/t/token-export-is-tokens-studio-format-not-dtcg-2025-10/10544
    title: Penpot token export writes Tokens Studio format, not DTCG 2025.10 (community report)
---

# Purpose

The owner asked which standards the design system can use ([owner-1210]).
This page answers it: every standard has a status, a reason and the place
where it becomes a rule with a check. Nothing here is a new requirement;
legal obligations come from [req] section 19 and gap G2, the rest is a
choice of how to meet existing requirements.

Status: **binding** (law or contract, via [req]), **adopted** (the design
system follows it, rules with checks), **reference** (consulted for
patterns, no rule binds to it), **rejected** (reason given).

# Accessibility law and norms

| Standard | Version (checked 2026-12-10) | Status | Why | Where |
|---|---|---|---|---|
| BITV NRW + BGG NRW | in force | binding **[V]** ([req] §19, G2 still [V]) | Public NRW university; the ordinance points to EN 301 549 | [WCAG matrix](/design/wcag.md); statement + feedback #240 |
| BITV 2.0 (federal) | 2019 | reference | Not binding for a Land body; NRW mirrors its duties (statement, feedback) | #240 |
| EN 301 549 | V4.1.1 (2026-09-02), OJEU citation expected 2027-01-22 ([en301549]) | adopted | Harmonised standard behind BITV; V4.1.1 moves clause 9 to WCAG 2.2 AA. Following V4.1.1 now avoids a second migration after the citation | clause 9 via [WCAG matrix](/design/wcag.md); clauses 5.2, 7, 11.8, 12 in the same page |
| WCAG 2.2 AA (= ISO/IEC 40500:2025) | Recommendation 2023-10-05 | adopted (since PR #230) | Contains 2.1 AA that [req] names; adds focus, dragging, target size, authentication, which the boards and the second factor need | [WCAG matrix](/design/wcag.md), all 55 A/AA criteria |
| WCAG 2.2 AAA | - | reference; one criterion adopted | 2.3.3 Animation from Interactions costs one CSS block (DS-MOT-02); the rest is not asked for | DS-MOT-02 |
| WCAG 3 | Working Draft | rejected | Not stable, not referenced by any law; APCA contrast is part of it and not normative | - |
| WAI-ARIA 1.2 + ARIA Authoring Practices Guide (APG) | Recommendation 2023; APG living note | adopted | Native HTML first (DS-CMP-01, DS-CMP-04 `<dialog>`); where a widget has no native element, the APG pattern and its keyboard model are the rule | DS-CMP-01, DS-CMP-04, #227 |
| ATAG 2.0 part B | Recommendation 2015 | reference | EN 301 549 11.8 (authoring tools) uses it; binds the wiki editor | #241 |
| HTML-AAM, accname 1.2 | living | reference | Accessible names come from labels (DS-CMP-03); axe implements accname | DS-CMP-03 |
| DIN SPEC 33429 (Leichte Sprache) | 2023 | reference **[U]** | Whether BITV NRW asks for Leichte Sprache explanations for an internal tool is not verified | #240 |

# Usability and ergonomics

| Standard | Status | Why | Where |
|---|---|---|---|
| DIN EN ISO 9241-110:2020 (interaction principles) | adopted as vocabulary | Its seven principles map onto the UX metrics: suitability for the task (TS, SE), self-descriptiveness (DS-CMP-02 `disabledReason`), conformity with expectations (DS-LAY-01, DS-NAV-01), learnability (L), controllability (DS-FRM-05, undo), use error robustness (ERR, DS-FRM-02), user engagement (not measured) | [Checks](/design/checks.md) metric map |
| DIN EN ISO 9241-11:2018 (usability: effectiveness, efficiency, satisfaction) | adopted as definition | TS = effectiveness, SE/KLM = efficiency; satisfaction is not measurable by tooling and stays [U] | /ai-control/ux-metrics.md |
| DIN EN ISO 9241-161:2016 (visual user-interface elements) | reference | Names elements and states; KERN cites it ([kern-a11y]) | [Components](/design/components.md) |
| DIN EN ISO 9241-112:2017 (presentation of information) | reference | Grouping, salience; covered by layout rules | [Layout](/design/layout.md) |
| DIN 5008:2020 (German text conventions) | adopted for formats | Dates `10.12.2026`, times `14:30 Uhr`, numbers `1.234,5`, through `Intl` with locale `de-DE` (CLDR), never hand-built | [U] review until the first date column |
| ISO 8601 | adopted for data | Machine formats in URLs, API and storage; never shown to users | review |

# Design system practice

| Standard | Status | Why | Where |
|---|---|---|---|
| W3C DTCG Design Tokens Format 2025.10 ([dtcg]) | reference; idea #242 | First stable token format. Today the roles are Tailwind families in `tokens.ts` and no second theme or brand exists ([D] in [System](/design/system.md)); a JSON source would add a generator without a consumer. Becomes adopted when a second theme, a brand or the Penpot exchange (#79) needs it. Penpot's export is reported as Tokens Studio format, not DTCG ([penpot]) **[U]** | #242 |
| KERN UX-Standard ([kern], [kern-a11y]) | reference | German public-sector design system, IT-Planungsrat product from 2027, open source, BITV 2.0 AA. Its code is plain HTML/CSS with Angular and Vue adapters; the client is React + Tailwind, so the components are not taken over. Its German texts, form patterns and accessibility notes are the first reference for German wording and forms | DS-TXT-*, DS-FRM-* reviews |
| GOV.UK Design System | reference | Best-documented research behind form and error patterns (one thing per page, error summary); patterns, not looks | DS-FRM-02, DS-FBK-03 |
| IBM Carbon, Material 3 | reference | Dense data tables and enterprise boards (Carbon), state layers (Material); used for patterns only | [Patterns](/design/patterns.md) |
| Digitale Dachmarke (federal) | rejected | Federal branding; the client is a university-internal tool | - |
| University corporate design | **[U]** open | No owner requirement names a brand; DS keeps neutral zinc/sky until one does | [Tokens](/design/tokens.md) |

# Decisions

* **[D]** EN 301 549 V4.1.1 and WCAG 2.2 AA are the target now, before the
  OJEU citation: V4.1.1 is published, and V3.2.1 (WCAG 2.1) would only
  have to be redone ([en301549]).
* **[D]** Every WCAG 2.2 A and AA criterion has one row in the
  [WCAG matrix](/design/wcag.md) with its rules, status and reason; the
  matrix is checked, not trusted (DS-STD-01).
* **[V]** The BITV duties beyond WCAG (statement on accessibility, feedback
  mechanism) are built as #240, consistent with G2.
* **[D]** Native HTML before ARIA; ARIA only after the APG pattern for the
  widget, and only inside `resources/js/ui/` (DS-CMP-01).
* **[D]** Reference systems (KERN, GOV.UK, Carbon, Material) give patterns
  and wording, never components or looks: one stack (React + Tailwind),
  one source of tokens.

# Rules

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-STD-01 | The [WCAG matrix](/design/wcag.md) has every WCAG 2.2 A/AA criterion and the named EN 301 549 clauses exactly once, with the right level; every named rule exists; a row marked CI names a rule whose check runs in CI, a row marked `#N` a rule or note naming that issue; `n/a` and `[U]` rows give a reason | CI `resources/js/ui/standards.test.ts` | AXE | - |
