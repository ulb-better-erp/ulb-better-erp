---
type: log-entry
date: 2026-12-18T20:30
kind: Decision and code
issues: [778, 780]
---

The owner asked whether a UX pipeline checks click paths and UX standards
for every area. Found: the click-path budget counted unreachable pages
instead of naming them, so a new page could hide behind a fixed one, and
only 4 of 37 pages were the goal of an active scenario. Decided without
the owner (PR 782): `notReached` and the new `pagesWithoutTask` name
their pages and only shrink, so every new page comes with a link and a
task scenario ([UX standards](/ai-control/ux-standards.md)). Six
scenarios added; the V4 flags page has no link (#780).
