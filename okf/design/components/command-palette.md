---
type: Design
title: Command palette
description: Palette (Ctrl+K) over commands, pages and records; ActionOption; search sources per bundle; rules DS-NAV-05, DS-NAV-06.
tags: [ui, components, navigation, search, keyboard, accessibility, registry]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-14T22:40:00Z }
sources:
  - id: owner-2210
    resource: project thread "Add command palette for navigation and actions", 2026-12-14 22:10 UTC (owner)
    title: "klare Aussagen, was ich wo finde ... am besten gibt es aber auch eine command palette, wo ich dann selbst suchen, aktionen und einstellungen finde, wie in vscode ... oder sogar ganze aktionen triggern kann wie in obsidian nach commands und dateien sortiert"
---

# Why **[E]** ([owner-2210])

Clear labels in predictable places ("information scent") stay the main
way to find things. The palette is the fast path for who knows where to
go: search, actions and settings in one field, like VS Code and Obsidian,
results sorted into commands and records. Issue #285; more sources #394.

# Components

| Component | Role |
|---|---|
| `Palette` (`resources/js/shell/Palette.tsx`) | the button "Befehle Strg+K" in the top bar and the modal dialog; logic in `palette.ts` |
| `ActionOption` (`resources/js/ui/controls.tsx`) | an option of a listbox that a combobox drives; registers as a button, so the AI bridge sees and presses it |
| `shortcuts.ts` | the one list of keyboard shortcuts and the one global key listener |

# What it offers **[V]**

* **Befehle**: every enabled, visible action of the current page from the
  UI registry ([UI bridge](/ai-control/ui-bridge.md)), settings included
  (the theme switch names its state). No list per page: a new button is in
  the palette when it is on the page.
* **Seiten**: every link of the page (navigation, spaces), once per target.
* **Einträge**: records from the server, `GET /api/search?q=` (registry
  command `search.index`, also an MCP tool): spaces, work items, tickets,
  wiki pages, catalog entities. The top-bar search page `/search` shows
  the same groups.
* A leading `>` shows only commands (VS Code). Matching is fuzzy for
  commands and pages (characters in order, word starts and runs first),
  "title contains" on the server, at least 2 characters.
* Running: a page is visited; a command clicks the registered element
  itself (as `press` of the bridge does), so it goes through the real
  event path and its own checks.

# Search sources **[V]**

Each bundle registers a `SearchSource { bundle, group, find }`
(`src/registry/search.rs`) next to its pages, or `NotSearchable { bundle,
reason }`. A source reads at most 64 candidates by title and keeps those
the record's own read check admits (`visible_item`, `visible_ticket`,
`visible_page`); the core drops hits in a space the caller does not see or
where the bundle is switched off. Known limit: a requester outside the
team does not find their own ticket here (the portal lists it).

# Rules

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-NAV-05 | The palette opens from every page with Ctrl+K / Cmd+K and from a visible button in the top bar; it is a native modal `<dialog>` (DS-CMP-04) with the APG combobox pattern: focus stays in the field, `aria-activedescendant` names the active option, arrows move with wrap-around, Enter runs, Escape closes; a status line says how many results there are. It lists no record the person cannot open | CI `palette.test.ts`, `design-rules.test.ts` (DS-CMP-04); server: `tests/search.rs` `every_bundle_declares_its_search`, `every_hit_opens_for_whoever_found_it` (every demo account and an outsider; each hit's page answers 200 for who found it) | SE, KLM | [U] scenario after the click-path budgets land |
| DS-NAV-06 | Every keyboard shortcut needs Ctrl or Cmd (WCAG 2.1.4) and is listed in `shortcuts.ts`; no other file listens for keys on the window or document | CI `shortcuts.test.ts` | KLM | all |
