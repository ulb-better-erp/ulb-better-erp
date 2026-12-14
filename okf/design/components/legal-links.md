---
type: Design
title: LegalLinks and the legal text page
description: Barrierefreiheit, Datenschutz and Impressum on every page; the page that shows the organisation's privacy notice or imprint.
tags: [ui, components, shell, privacy, imprint, accessibility]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-14T07:00:00Z }
---

# `LegalLinks` (`resources/js/shell/LegalLinks.tsx`)

Three links at the same place on every page (WCAG 3.2.6, DS-LAY-05):
`AccessibilityLink` ("Barrierefreiheit", #240), "Datenschutz"
(`/datenschutz`, `shell.privacy`) and "Impressum" (`/impressum`,
`shell.imprint`, #271). The last entries of the shell navigation, and at the
end of `main` on pages without the shell (sign-in, second factor, error,
the statement and the legal texts themselves). `path` marks the current
page with `aria-current="page"` and bold text.

| State | Look | Check |
|---|---|---|
| on any page | three underlined links | `design-rules.test.ts` DS-LAY-05 (static: shell or `<LegalLinks`), `design-walk.spec.ts` (each link once on every page) |
| current page | bold, `aria-current="page"` | `tests/legal.rs` renders the page |

# Page `legal/Text` (`resources/js/pages/legal/Text.tsx`)

Shows the organisation's own text of the privacy notice or the imprint,
reachable signed out. The text is a plain text file named by
`LEGAL_PRIVACY_PATH` or `LEGAL_IMPRINT_PATH` (in Compose production:
`ULB_LEGAL_DIR` with `datenschutz.txt` and `impressum.txt`), read on every
request. Paragraphs are separated by blank lines and keep their line breaks
(an address); a paragraph of one line starting with `## ` is a heading.
Never rendered as HTML. Without a text it says "Der Betreiber hat diesen
Text noch nicht hinterlegt."; a public production start without both texts
stops ([production](/ops/production.md)).
