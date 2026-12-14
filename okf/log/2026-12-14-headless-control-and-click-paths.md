---
type: log-entry
date: 2026-12-14T23:00
kind: Feature
issues: []
---

The owner asked for a way to drive the app in a debug build without a
browser or HTML, a cheap state, click paths as tests and UX gates from
standards. The UI bridge now also runs without a browser: the real client
in happy-dom against the real server, the same state as Chromium on every
page a click reaches (desktop and phone, `headless.spec.ts`). A compact
state and diffs, and `npm --prefix e2e run ui` with fixed commands
([headless control](/ai-control/headless.md)). A walk over every link on
demo data gives the shortest click path to each page (deepest 3) and
checks ISO 9241-110 rules; budgets in `e2e/clickpath-budgets.json` only
tighten, each scenario has its step budget ([UX standards](/ai-control/ux-standards.md),
with the research on standards for enterprise software).
