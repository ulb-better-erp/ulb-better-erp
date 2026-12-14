---
type: Design
title: Layout and navigation
description: Shell layout, left navigation, chat column, V3 band, page structure and the phone layout, with their checks, metrics and scenarios.
tags: [ui, design-system, shell, navigation, layout]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-09T14:00:00Z }
sources:
  - id: shell
    resource: /architecture/shell.md
    title: Application shell, decisions of #15
  - id: zones
    resource: /architecture/zones.md
    title: Z1 permanent V3 band
---

Layout decisions and their reasons are in [shell]; this page lists the
rules with their checks.

# Shell

Desktop (≥ 768 px): grid `16rem | top bar over work area | 20rem` (chat
open) or `3rem` (chat collapsed); band above. Phone: top bar with "Menü", work area,
chat column at 85 % when open or `3rem`.

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-LAY-01 | Every page inside the app uses the shell as persistent layout (`Page.layout = page => <Shell>{page}</Shell>`); chat is not remounted on navigation | CI `ZoneBand.test.ts` (shell or own band), `tests/shell.rs` | CLS, INP | morning-round |
| DS-LAY-02 | A page has a German tab title equal to its `h1`, and exactly one `h1`: shell pages through `Page`, others with `<Head title>` and `h1` | CI `design-rules.test.ts`; `shell.spec.ts` (title) | L, AXE | all |
| DS-LAY-03 | The work area scrolls on its own; navigation and chat stay | CI `shell.spec.ts` (chat never covered) | L, CLS | - |
| DS-LAY-04 | Reflow at 320 CSS px without horizontal scroll (WCAG 1.4.10) | CI `design-walk.spec.ts` | AXE | phone-ticket-glance |
| DS-LAY-05 | Every page links the statement on accessibility, the privacy notice and the imprint at the same place (WCAG 3.2.6, #240, #271): pages with the shell through its navigation, others with `LegalLinks` in `main`, these pages themselves included | CI `design-rules.test.ts` (static), `design-walk.spec.ts` ("Barrierefreiheit", "Datenschutz" and "Impressum" once on every page) | L | - |

# Navigation (UX-01, UX-03)

Top bar: search, dark-mode switch (on a phone the menu button first, the
search on its own row). Navigation: "Mir zugewiesen", then the entries of
`navigation.ts`, then the bundles' entries (`NavEntry`, shared prop
`navigation`, only bundles on for the instance), then "Räume" (spaces the user sees), foot: zone switch,
"Änderungen", signed-in name, "Abmelden".

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-NAV-01 | The search is in the top bar above the work area on every page, on a phone too without opening the menu; "Mir zugewiesen" is the first entry of the navigation at the top left **[E]** (owner, 2026-12-10: the prototype is the preferred UI; before: search in the navigation) | CI `shell.spec.ts`, `navigation.test.ts` | SE, KLM, L | search, assigned, morning-round |
| DS-NAV-02 | The current entry has `aria-current="page"` and a visible current style: accent tint and semibold text (`CURRENT` in `Shell.tsx`); every entry starts with an icon (DS-ICO-01) | CI `spaces.spec.ts` (`aria-current` on a space), `navigation.test.ts` (icon); style [U] not asserted | L | assigned |
| DS-NAV-03 | A bundle adds entries without editing shared lists | [U] open in [shell]; `cargo xtask central-lists` blocks the mixed PR | - | - |
| DS-NAV-04 | Every page is reachable from the navigation or from a badge; no orphan page **[V]** | CI `tests/navigation.rs`: every page route without parameters has a `NavEntry` (or a shell link), every page of one space is a slot, every object page is linked from the client; scenarios measure it as L and DE | L, DE | morning-round, work-item-wiki-chat |

# Chat column (WI-02, CHT-02)

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-CHT-01 | Chat on the right, always visible, collapsible to a strip, never a floating button, never covered (by menu, dialog excepted) | CI `shell.spec.ts`, `chat.test.ts` | TS, DE | work-item-wiki-chat |
| DS-CHT-02 | Opening the menu on a phone collapses the chat for the moment only | CI `shell.spec.ts` | SE | phone-ticket-glance |

# V3 band (Z1)

| ID | Rule | Check | Metrics | Scenarios |
|---|---|---|---|---|
| DS-V3-01 | Red band "V3 – geschützter Bereich" on every page of the V3 build, sign-in, second factor and error page included; nothing in zone N | CI `ZoneBand.test.ts`, `tests/zones.rs`, `tests/zones_v3.rs`, `zone-band.v3.ts` | ERR | team-capacity-commit, ticket-assignee-capacity |
| DS-V3-02 | The zone switch is a full page load (`ActionAnchor`), shown only with `zoneLink` | [U] zone tests check the link prop, not the element kind | L | team-capacity-commit |

# Pages without the shell

Sign-in, second factor, error: centred `max-w-sm` column, own `h1`, own
`<ZoneBand />`, theme like every page (DS-THM-02). Error page: German text
per status (`errorText` in `pages/Error.tsx`), never the framework's
English message, and one way forward ("Zur Startseite", DS-FBK-03).
