---
type: Design
title: ClassBadge
description: Small label with an artefact's confidentiality class (V1, V2, V3) on its page and in every list row (CLS-02.13, CLS-02.14).
tags: [ui, components, references, classes]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-20T13:20:00Z }
---

# `ClassBadge` (`resources/js/references/ClassBadge.tsx`)

The confidentiality class of one artefact (requirement, ticket, wiki page)
as a small monospace label: `V1` neutral (zinc), `V2` accent (sky), `V3`
danger (red, like the V3 band). Screen readers hear
"Vertraulichkeitsklasse V2"; the visible text is only the class. An unknown
value looks like V3, so a broken class never looks harmless. It shows the
class as it counts (a V3 space makes everything in it V3), which the server
sends; the client never derives it.

| State | Look | Check |
|---|---|---|
| V1 | zinc border and text | `ClassBadge.test.tsx` |
| V2 | sky border and text | `ClassBadge.test.tsx`, E2E `artefact-classes.spec.ts` |
| V3 | red border and text | `ClassBadge.test.tsx` |
| unknown value | red, like V3 | `ClassBadge.test.tsx` |

Used on the page of a requirement, a ticket and a wiki page, next to the
heading's meta line, never inside the heading, so the page keeps its title
as its name (CLS-02.13). Used in each row of the requirement list, the own
tickets, a space's ticket queue, the wiki's page list, the search page, a
work item's wiki pages and every list of linked entries (CLS-02.14). The
command palette, a transient dialog, shows no badge.
