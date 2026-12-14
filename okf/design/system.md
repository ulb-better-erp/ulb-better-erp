---
type: Design
title: Design system of the web client
description: UI and UX rules element by element, each with the deterministic check that enforces it, the UX metrics it moves and the scenarios that exercise it.
tags: [ui, ux, design-system, accessibility, checks]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T14:00:00Z }
sources:
  - id: owner-1323
    resource: project thread, 2026-12-09 13:23 UTC (owner)
    title: "Design-System-Dokument, das UI und UX durchdekliniert, mit jeweils genannten deterministischen Prüfungen; Szenarien verfeinern es nach den Metriken."
  - id: req
    resource: /requirements/source-2026-12-08.md
    title: Requirements UX-01..06, WI-01..03, CHT-02, BRD-01..05, TKT-04, section 19 (BITV NRW)
  - id: metrics
    resource: /ai-control/ux-metrics.md
    title: UX metrics, formulas and budgets
  - id: scenarios
    resource: /ai-control/scenarios.md
    title: Scenarios on the UI bridge
---

# Purpose [E]

Every rule of the UI and UX is written once here, names the deterministic
check that enforces it, and links the UX metrics and scenarios that show
whether the rule helps ([owner-1323]). A scenario run that breaks a budget
points at the rules of the elements it touched; the fix changes a rule, its
check, or the code, never only the code.

# Pages

* [Tokens](/design/tokens.md) - colour roles, light and dark, type, spacing, radius, motion
* [Components](/design/components.md) - the controls of `resources/js/ui/`, badge and short info, dialog; states
* [Layout and navigation](/design/layout.md) - shell, navigation, chat column, V3 band, pages, phone
* [Patterns](/design/patterns.md) - forms, tables, boards, feedback and errors, empty and busy states
* [Accessibility and language](/design/accessibility-language.md) - WCAG 2.2 AA, keyboard, German text, "Sie"
* [Standards](/design/standards.md) - which norms the system follows (WCAG 2.2, EN 301 549 V4.1.1, BITV NRW, ARIA APG, ISO 9241, DTCG, KERN) and why
* [WCAG matrix](/design/wcag.md) - every WCAG 2.2 A/AA criterion and EN 301 549 clause with rules and check status
* [Checks and metrics](/design/checks.md) - every check with its rules, where it runs; rule to metric and scenario map

# How to read a rule

Each page has a table: **ID** (`DS-<AREA>-<n>`, stable, never reused),
**rule**, **check**, **metrics**, **scenarios**.

Check status:

* **CI** - runs in the CI Gate today; the file is named.
* **#N** - check planned in issue N; the rule holds by review until then.
* **[U]** - no deterministic check possible or none planned; reason given.

Markers: **[E]** owner decision, **[D]** Claude under the owner's delegation
of 2026-12-08 (overridable), **[U]** unverified, **planned** = element does
not exist yet; its rules bind the bundle that builds it.

Metric short names (definitions and budgets in [metrics]): TS task
success, SE step efficiency, L lostness, DE dead ends, DWF disabled
without way forward, ERR errors, KLM predicted time, LCP, INP, CLS, AXE
serious/critical axe violations, P95 server latency.

# Decisions

* **[D]** The design system is Tailwind's default scales plus the roles in
  `resources/js/ui/tokens.ts`; no own CSS variables until a second theme
  or a brand needs them (no owner requirement names one).
* **[D]** Static rules read the source (`resources/js/ui/design-rules.test.ts`,
  `npm test`) so they hold on pages no browser test visits; browser rules
  (axe, geometry, focus) run in Playwright; flow rules run as scenarios.
* **[D]** No screenshot comparison. Binary baselines change with every
  visual edit and would be a merge-conflict hotspot (goal 0 conflicts,
  okf/ops/merge-conflicts.md); geometry assertions (overlap, size, scroll)
  check what matters instead.
* **[D]** A new component file under `resources/js/{ui,shell,references}/`
  fails `npm test` until [Components](/design/components.md) or its own
  page under `okf/design/components/` names it (DS-DOC-01). A new
  component gets its own page: `components.md` is a shared file
  (shared-files check).
