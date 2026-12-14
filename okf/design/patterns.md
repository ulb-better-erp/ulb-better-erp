---
type: Design
title: Patterns - forms, tables, boards, feedback
description: Rules for forms, tables, boards, messages, errors, empty and busy states; what exists and what binds future bundles, with checks, metrics, scenarios.
tags: [ui, ux, design-system, forms, boards, feedback]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T14:00:00Z }
sources:
  - id: req
    resource: /requirements/source-2026-12-08.md
    title: BRD-01..05, WI-01, WI-08, TKT-04, UX-04
  - id: metrics
    resource: /ai-control/ux-metrics.md
    title: Dead ends, errors, step efficiency
---

# Forms

Exists: sign-in, second factor, search (navigation), link a reference
(`pages/references/Show.tsx`).

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-FRM-01 | Every field has a visible German label (`<label>` around `Field labelled`) or, for the search box only, a placeholder plus `aria-label` | CI axe `label`; DS-TXT-01 | AXE, ERR | sign-in, search |
| DS-FRM-02 | A field error names the cause in German, sits next to the form as `role="alert"` and is linked to the field (`aria-invalid` + `aria-describedby`) | CI `field-error.test.tsx` (`Field` + `FieldError`, error without `errorId` throws; `errorId` typed), `design-rules.test.ts` (`role="alert"` only in `FieldError` and `Alert`, the page-level message), `sign-in.spec.ts` (description of the field) | ERR, TS | sign-in-wrong-password |
| DS-FRM-03 | Submit is disabled while sending, with the reason `t('ui.busy')`; a second press cannot send twice | CI `registry.test.ts` (reason); double send [U] not asserted | DWF, ERR | sign-in |
| DS-FRM-04 | Browser hints set: `autoComplete`, `inputMode`, `type` (`email`, `password`, `one-time-code`) | [U] review; KLM shows the cost of typing | KLM | sign-in |
| DS-FRM-05 | A failed submit keeps what the user typed, except secrets (`resetOnError={['password']}`); a successful send empties a field only while it still holds the sent text (`clearSent` in `ui/fields.ts`), so text typed during the request stays (#332) | [U] failed submit not asserted yet (`references.spec.ts` asserts the opposite case: a linked field is emptied); `design-rules.test.ts` forbids `set…('')` | SE, KLM | sign-in-wrong-password |
| DS-FRM-06 | E-mail, password and one-time-code fields carry their `autoComplete` token (`username`/`email`, `current-password`/`new-password`, `one-time-code`); no handler blocks paste, copy or cut (`onPaste`, `onCopy`, `onCut`), so password managers and pasting work (WCAG 1.3.5, 3.3.8) | CI `standards.test.ts` | KLM, ERR | sign-in |

# Tables and lists (planned)

Exists only as plain lists (spaces, links). The first table comes with work
items (#22) or tickets (#49).

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-TBL-01 | A real `<table>` with `<th scope>`; a list is a `<ul>` with `aria-label` | CI axe `th-has-data-cells`, `list` in `design-walk.spec.ts` | AXE | morning-round |
| DS-TBL-02 | A row's main action is one registered `ActionLink` per row (`area.open:<id>`), so the AI and the keyboard find it by ID | CI DS-CMP-01; IDs by review | SE, KLM | ticket-to-work-items |
| DS-TBL-03 | Empty table shows a German empty text, never an empty frame | [U] until the first table; then a Playwright test with no data | DE | assigned |

# Boards (planned, BRD-01..05, #26-#28, #219-#224)

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-BRD-01 | Dense board like R1B: WIP limit in the column header as "n / limit"; over the limit the header uses the notice role and says so in text, not colour only | to build with #26: Playwright + axe | AXE, ERR | board-wip-limit |
| DS-BRD-02 | Every drag has a keyboard and AI equivalent: a registered "Verschieben nach …" action per card (drag alone fails WCAG 2.5.7) | to build with #220/#222: bridge test presses the action | TS, SE, INP | board-wip-limit |
| DS-BRD-03 | A refused drop says why ("Regelspalte ohne Zielwert") as `disabledReason` of the move action | with #221 | DWF | board-wip-limit |
| DS-BRD-04 | A card opens the short info first (WI-01), full page one press away | DS-REF-02 pattern | SE, L | board-wip-limit |

# Feedback and errors

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-FBK-01 | Success or state notes as `role="status"` (notice colours), errors as `role="alert"` (danger text); never colour alone | CI axe; roles by review [U] | ERR | sign-in-wrong-password, flow-release-and-undo |
| DS-FBK-02 | An unexpected `role="alert"`, a 4xx/5xx or a console error during a scenario is a failure | CI scenario metrics (PR 203) | ERR | all |
| DS-FBK-03 | Every error page and message says the cause in German and offers a way forward; no dead end | CI `design-rules.test.ts` (error page title + h1), DE in scenarios | DE, L | all |
| DS-FBK-04 | Notifications (planned, G5) never cover the chat column or a focused control | with G5: geometry test like DS-CHT-01 | DE | - |
| DS-FBK-05 | Busy longer than ~1 s shows Inertia's progress bar (accent colour); no spinner that hides content | [U] review; P95 and LCP budgets keep it rare | P95, LCP, INP | all |

# Empty states

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-EMP-01 | An empty view says in one German sentence what is missing and, where possible, what to do ("Geben Sie links einen Suchbegriff ein.") | CI `shell.spec.ts` (assigned, search) [U] for new views | DE, L | assigned, search |
