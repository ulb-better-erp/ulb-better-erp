---
type: log-entry
date: 2026-12-18T17:30
kind: Decision
issues: [778, 779, 780]
---

The owner asked whether a UX pipeline checks click paths and UX standards
for every area, and whether the requirement tests ask for a test per
aspect. Found: the click-path budget counted unreachable pages instead of
naming them, only 4 of 37 pages were the goal of an active scenario, and
one test could stand for several criteria of one requirement while no
field recorded whether the criteria cover the text. Decided without the
owner: `notReached` and `pagesWithoutTask` name their pages and only
shrink (#778, [UX standards](/ai-control/ux-standards.md)); every
requirement file carries `x-ulb-aspects`, `open` or the fingerprint of
its reviewed text and criteria, and each criterion needs a test of its
own (#779, [acceptance](/requirements/acceptance.md)). First review: 84
split requirements stamped, BRD-06.2, CHT-03.3 and CHT-04.3 added; the
V4 flags page has no link (#780).
