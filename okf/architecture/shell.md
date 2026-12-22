---
type: Architecture
title: Application shell
description: Layout, navigation, chat column, light/dark switch, translation layer and the V3 zone band of the web client (issue 15).
tags: [ui, shell, navigation, i18n, theme, chat, v3]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T18:45:00Z }
sources:
  - id: req
    resource: /requirements/source-2026-12-08.md
    title: Requirements UX-01..06, WI-02, CHT-02
  - id: zones
    resource: /architecture/zones.md
    title: Security zones, Z1 (permanent V3 band)
---

# Requirements

| ID | Requirement | Where |
|---|---|---|
| UX-01, UX-03 | Simple like Businessmap; search in the top bar and "Mir zugewiesen" as the first entry at the top left (owner, 2026-12-10: the prototype is the preferred UI) | `resources/js/shell/Shell.tsx`, `navigation.ts` |
| UX-02 | Light by default, working switch, never follows the system mode | `shell/theme.ts`, `@custom-variant dark` in `resources/css/app.css` |
| UX-04, UX-06 | German, not technical | `resources/js/i18n/de/`, `t()` |
| WI-02, CHT-02 | Chat right, always visible, collapsible, no floating button, never covered | chat column in `Shell.tsx`, `shell/chat.ts` |

# Decisions

* **[D]** Every visible text goes through `t(key)` from `resources/js/i18n`;
  only German ships. Keys are typed, so a missing key fails `tsc`.
* **[D]** One text file per top-level key: `resources/js/i18n/de/<key>.ts`
  exports its texts and adds the member `<key>` to the interface `Texts`
  (`resources/js/i18n/texts.ts`) by declaration merging; `de.ts` joins the
  folder with `import.meta.glob` and holds no text. A new area adds a file
  and edits no shared one (2026-12-16: five bundle lanes conflicted in the
  one `de.ts`). `index.test.ts` checks that every file declares the member
  named after it. Decided by Claude under the owner's delegation.
* **[D]** Forms of address: "Sie".
* **[D]** Theme choice is stored in the browser (`localStorage` key
  `ulb.theme`) and applied before the first render; without a stored
  choice the page is light. Tailwind's `dark:` variant is bound to the
  class `.dark` on `<html>`, not to `prefers-color-scheme`.
* **[D]** Chat column: open by default from 768 px width, collapsed to a
  3 rem strip with the toggle below that; the choice is stored
  (`ulb.chat`). Collapsed is still a visible column at the right edge, never
  a floating button. On a phone the open chat takes 85 % of the width
  beside the work area instead of covering it; the open menu sits above the
  work area and never covers the chat. Opening the menu collapses the chat
  for the moment without changing the stored choice.
* **[D]** Pages use the shell as Inertia persistent layout
  (`Page.layout = page => <Shell>{page}</Shell>`), so the chat column is not
  remounted on navigation. Pages without the shell (sign-in) leave it out.
* **[D]** Zone band: the shell shows a red band "V3 – geschützter Bereich"
  when the shared page prop `zone` is `v3` (any case). Zone N sends nothing.
  Who sets the prop comes with the V3 deployment.
* **[D]** The V3 band shows on every page of the V3 zone, the sign-in page
  included: a user must see which zone they sign in to (coordinator,
  2026-12-08). Built in #122: a page shows the band through the shell
  layout or renders `<ZoneBand />` itself (sign-in, second factor, error
  page). Checked three ways: `resources/js/shell/ZoneBand.test.ts` (every
  file in `resources/js/pages/` does one of the two), `tests/zones.rs` /
  `tests/zones_v3.rs` (every page route shares `zone`, see
  [zones](/architecture/zones.md)) and `e2e/tests/zone-band.v3.ts`
  (browser, V3 build).
* **[D]** Signed-in user and "Abmelden" (POST `/logout`) appear at the foot
  of the navigation when the shared prop `auth.user` is set (contract with
  issue 8).
* **[D]** Routes `/assigned` and `/search?q=` render empty states until
  work items and search (G4 in conflicts) exist; the search term is cut to
  200 characters on the server and in the input.
* **[D]** The tab title is the German page title alone (no application
  name, which defaults to the framework's name).
* **[D]** The skeleton's welcome page, its WebGPU terrain and images are
  removed, and with issue #121 also the npm packages `vgpu`, `@vgpu/wgsl`,
  the WGSL Vite plugin and the then unused override of
  `@modelcontextprotocol/server`. `cargo xtask npm-deps` keeps unused
  packages out ([CI](/ops/ci.md)).

* **[D]** A page never names a prop the shell shares (`spaces`,
  `navigation`, `auth`, every key of the middleware's `props!` in
  `src/http/middleware/handle_inertia_requests.rs`). A page prop of the
  same name replaces the shared one without an error: `/bi` and
  `/requirements` sent their own `spaces` (where the person may build or
  write) and the navigation lost the other spaces on these pages (#1014,
  found by the usability audit of 2026-12-22). Pages name what the list
  means (`editableSpaces`, `writableSpaces`) and write their props with
  `props! { ... }`, the form the check reads.

# Tests

* `tests/page_props.rs`: reads every `props! { ... }` of `src/` and
  `crates/` and fails on a key the middleware shares, and on a `props!`
  with other brackets. **[U]** Props added without the macro are not read;
  none exist today.
* Rust feature tests `tests/shell.rs`: pages, German `lang`, search term.
* Unit tests `npm test` (Vite+ test): theme, chat default, props, navigation order, text table
  (no empty text, no jargon).
* Playwright `e2e/tests/shell.spec.ts`, desktop and phone: one test per
  acceptance criterion, plus axe-core with no violations on every shell page,
  in light and dark, with menu and chat open.

# Open

* **[V]** A bundle adds its navigation entry next to its views with
  `inventory::submit!(NavEntry { bundle, path, label, icon })`
  (`src/registry/navigation.rs`); the shared prop `navigation` lists the
  entries of bundles that are on for the instance, the shell shows them
  below its own. `tests/navigation.rs` fails for a page nobody can click to.
