---
type: Design
title: Accessibility and language
description: WCAG 2.2 AA, keyboard and pointer rules, German text, formal address and typography, with checks, metrics and scenarios.
tags: [ui, accessibility, wcag, i18n, language]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T14:00:00Z }
sources:
  - id: req
    resource: /requirements/source-2026-12-08.md
    title: section 19 (BITV NRW / EN 301 549 -> WCAG 2.1 AA), UX-04, UX-06
  - id: gaps
    resource: /requirements/conflicts.md
    title: G2 accessibility [V] axe in Playwright
  - id: wcag22
    resource: https://www.w3.org/TR/WCAG22/
    title: WCAG 2.2 (2.4.11 Focus Not Obscured, 2.5.7 Dragging, 2.5.8 Target Size)
---

# Accessibility [D]

The criterion-by-criterion view is the [WCAG matrix](/design/wcag.md);
the choice of standards is on [Standards](/design/standards.md).

Target WCAG 2.2 AA: it contains 2.1 AA, which BITV NRW asks for ([req]
section 19, [gaps] G2), and adds focus, dragging and target size, which
the boards need.

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-A11Y-01 | No axe violation (tags wcag2a/aa, wcag21a/aa, wcag22aa) on any page, light and dark, desktop and phone, menu and chat open | CI `shell.spec.ts`, `spaces.spec.ts`, `references.spec.ts`; scenarios after every step (PR 203); every page: CI `design-walk.spec.ts` | AXE | all |
| DS-A11Y-02 | Everything works by keyboard in DOM order; focus is visible and never covered by band, menu or chat (2.1.1, 2.4.3, 2.4.7, 2.4.11) | CI `keyboard-walk.spec.ts` (Tab reaches every enabled action and field once in DOM order, look changes on focus, centre not covered); static rule in `design-rules.test.ts`: no segmented date or time field (`date`, `time`, `datetime-local`, `month`, `week`), which takes one Tab stop per segment on a phone (#50); V3 band: not walked in the V3 build [U] | KLM, TS | sign-in, search |
| DS-A11Y-03 | Targets ≥ 24 × 24 CSS px (2.5.8); every drag has a single-pointer and keyboard alternative (2.5.7) | CI `keyboard-walk.spec.ts` (size); drags: DS-BRD-02 | INP, KLM | board-wip-limit |
| DS-A11Y-04 | Reflow at 320 CSS px and text zoom 200 % without loss (1.4.4, 1.4.10) | CI `design-walk.spec.ts` (320 CSS px = 400 % zoom of 1280 px, covers 200 %) | AXE | phone-ticket-glance |
| DS-A11Y-05 | Page language `de` on `<html>` | CI `tests/shell.rs`, `shell.spec.ts` | AXE | - |
| DS-A11Y-06 | Landmarks: one `main`, `nav` "Hauptnavigation", `aside` "Chat", `search` form | CI axe default rules incl. `region` in `shell.spec.ts`; `spaces.spec.ts` (region "Räume") | L | all |
| DS-A11Y-07 | Focus is never hidden: `outline-none`, `outline-hidden` or `outline-0` only with a `focus-visible:outline-*` partner in the same class list; focus is an outline, a `ring` (box shadow) only in addition, because forced-colours mode removes shadows (2.4.7) | CI `standards.test.ts`; forced colours in the browser: CI `preferences-walk.spec.ts` | AXE, KLM | sign-in |
| DS-A11Y-08 | Text spacing per WCAG 1.4.12 and both phone orientations (1.3.4) lose no content or function | CI `preferences-walk.spec.ts` (no clipped or overlapping control, no sideways scroll; portrait and landscape) | AXE | phone-ticket-glance |
| DS-A11Y-09 | The statement on accessibility (`/barrierefreiheit`, signed out too) lists exactly the WCAG criteria that the [WCAG matrix](/design/wcag.md) marks `[U]` or with an open issue, each with a German title and reason (`accessibility.gaps` in `resources/js/i18n/de/accessibility.ts`) | CI `standards.test.ts` (keys = matrix rows), `tests/accessibility.rs` (guest and signed in) | - | - |

Not measurable by tooling: whether screen-reader users understand a flow,
cognitive load. Needs people; the report says so ([metrics] "Not
measurable").

# Language (UX-04, UX-06)

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-TXT-01 | Every visible text and accessible name comes from `t(key)` (`resources/js/i18n/de/`); no literal text in JSX or in `title`, `aria-label`, `placeholder`, `alt`, `label` | CI `design-rules.test.ts` (heuristic, see below); keys typed by `tsc` | ERR | all |
| DS-TXT-02 | No technical jargon for stakeholders (null, error, id, url, api, json, http, token, session, dashboard, toggle) | CI `i18n/index.test.ts` | L, SE | all |
| DS-TXT-03 | Formal address "Sie", never "du" | CI `design-rules.test.ts` | - | - |
| DS-TXT-04 | German typography: „…“ quotes, "…" ellipsis, "–" dash | CI `design-rules.test.ts` (no `"` and no `...` in texts) | - | - |
| DS-TXT-05 | Server texts the user sees are German too; English framework messages never reach the page (error page maps by status) | CI DS-LAY-02 for the error page; server messages [U] review | ERR | all |
| DS-TXT-06 | Issue bodies and findings never carry app text (AC-Q5) | CI `findings.spec.ts` (PR 203) | - | - |

**[D]** DS-TXT-01 is a source heuristic: it finds `>Text<`, text alone on
a line after a tag, and literal values of the five attributes. It misses
text built in TypeScript outside JSX; DS-TXT-05 and review cover that.
