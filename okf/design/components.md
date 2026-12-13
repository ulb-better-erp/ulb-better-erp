---
type: Design
title: Components and their states
description: Every component of the web client that exists today, its states and the checks per state; planned components and the rules they inherit.
tags: [ui, design-system, components, states, ui-bridge]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T14:00:00Z }
sources:
  - id: bridge
    resource: /ai-control/ui-bridge.md
    title: AIC-01..07, registry of controls
---

`npm test` fails when a component file under `resources/js/{ui,shell,references}/`
or an exported control of `controls.tsx` is not named on this page in
backticks (DS-DOC-01, `design-rules.test.ts`).

# Controls (`controls`, `resources/js/ui/controls.tsx`)

The only way to put an interactive element on a page ([bridge] AIC-01).
Each registers `{id, label, kind, disabledReason, on, href}` in
`uiRegistry`; the AI reads and presses it without HTML.

| Component | Renders | States |
|---|---|---|
| `ActionButton` | `<button>`; `checked` makes it a switch (`role="switch"`, `aria-checked`), `expanded` writes `aria-expanded` | enabled, disabled with reason, on/off, busy (disabled with `t('ui.busy')`) |
| `ActionLink` | Inertia `<Link>` (no full load); `method` other than GET renders a button | enabled, disabled (plain text with `aria-disabled` and the reason as title, never a dead `href`), current (`aria-current="page"` in navigation) |
| `ActionAnchor` | `<a>` with a full page load (other zone, identity provider, error page) | enabled, disabled as above |
| `Field` | `<input>`; name from `<label>` (`labelled`) or `aria-label` | empty, filled, required, invalid (`aria-invalid` + `aria-describedby` to its `FieldError`; an error without `errorId` throws) |
| `TextArea` | `<textarea>`, registered as a field of type `textarea`; name as `Field` | as `Field` |
| `Select` | `<select>` with fixed `options` (value and text), registered as a field of type `select` (the bridge fills it by value); name as `Field` | as `Field` |
| `FieldError` | `<p role="alert">` with the id its fields name; renders nothing without an error | shown, absent |
| `Alert` | `<p role="alert">` for a message about the page, not one field (a failed load) | shown |

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-CMP-01 | No raw `<button>`, `<a>`, `<input>`, `<select>`, `<textarea>`, `<Link>`, `onClick` or ARIA widget role outside `resources/js/ui/` | CI `raw-controls.test.ts` | DE, DWF, TS | all |
| DS-CMP-02 | A disabled control always says why (`disabledReason`; no `disabled` prop, an empty reason throws) | CI `registry.test.ts` (type + runtime) | DWF, DE | sign-in (busy) |
| DS-CMP-03 | Every control has a German accessible name (`label`, from `t()`); the visible text equals it or is shorter | CI types (`label` required), DS-TXT-01; axe `button-name`, `link-name` | AXE, KLM | all |
| DS-CMP-04 | A dialog is a native `<dialog>` opened with `showModal()` and named by `aria-labelledby`/`aria-label`; no `role="dialog"` on other elements | CI `design-rules.test.ts`; Escape and focus return: CI `keyboard-walk.spec.ts` | DE, ERR | board-wip-limit (short info), work-item-wiki-chat |
| DS-CMP-05 | One primary action (accent filled) per form or dialog; others neutral | [U] review: "primary" is not visible to a static rule | SE, KLM | sign-in, team-capacity-commit |
| DS-CMP-06 | Pointer targets ≥ 24 × 24 CSS px, except links in running text (WCAG 2.5.8); nothing visually hidden that a pointer must reach | CI `keyboard-walk.spec.ts` (bridge actions; inline = `display: inline*` in a parent with more text); first finding fixed in #192 (search button) | INP, AXE | search, phone-ticket-glance |

# Shell parts (`resources/js/shell/`)

| Component | Role |
|---|---|
| `Shell` | persistent layout: band, navigation, work area, chat column; phone layout below 768 px. Holds `Navigation`, `ThemeSwitch`, `ChatColumn`, `PhoneLayout` |
| `AccessibilityLink` | "Barrierefreiheit" to the statement on accessibility (`/barrierefreiheit`, #240): last entry of the navigation, and at the end of `main` on pages without the shell (sign-in, second factor, error) |
| `Page` | `<Head title>` + the one `h1` of a shell page |
| `ChatPanel` | content of the chat column (CHT-01): the space chat with threads as expandable blocks (`ThreadBlock`), an artifact's thread (`ThreadView`), the composer; new messages over the space's private channel (`live.ts`, Echo to Reverb), else reload every 15 s. Space: the page's prop `chat` or `space`, else the space shown last |
| `ZoneBand` | red band "V3 – geschützter Bereich" when the page prop `zone` is `v3` |

Their rules are on [Layout and navigation](/design/layout.md).

# References (`resources/js/references/`)

| Component | Role | States |
|---|---|---|
| `RefText` | text in which every ID the reader may see (`WI-405`) renders as a badge; unknown or hidden IDs stay plain text | loading (plain text), loaded (badges) |
| `Badge` | the ID as an accent button; opens the short info in a `<dialog>` with "Schließen" and "Groß öffnen" (WI-01, WI-03, UX-05) | closed, open (`aria-expanded`), summary loaded only when open |

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-REF-01 | An ID is a badge only when the reader may see the target; otherwise plain text (no leak, okf/architecture/references.md) | CI `tests/references.rs`, `badges.test.ts`, `references.spec.ts` | ERR | work-item-wiki-chat, morning-round |
| DS-REF-02 | Short info first, full page one press away ("Groß öffnen") | CI `references.spec.ts` | SE, L, KLM | board-wip-limit, morning-round |

# Planned components

Not built yet; their rules bind the bundle that builds them, together with
the patterns of [Patterns](/design/patterns.md):

* **Board card and column** (board #26-#28, #219-#224): `ActionButton` per
  card, card opens the short info like `Badge` (DS-REF-02).
* **Table** (first list view of work items or tickets): see DS-TBL-*.
* **Tabs, menus, comboboxes**: only as components in `resources/js/ui/`
  with registry kinds; the ARIA widget roles stay forbidden elsewhere
  (DS-CMP-01).
* **Toast / notification** (G5): see DS-FBK-04.
