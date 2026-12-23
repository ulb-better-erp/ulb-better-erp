---
type: log-entry
date: 2026-12-23T19:30
kind: Fix
issues: [995, 1104]
---

A file of a space that is attached to a work item or a wiki page is now
hidden with it in the space's files (PR 1108,
[page](/architecture/files.md), F9). The files asked only whether the
space is visible; now a bundle that attaches files declares a
`files::FileHolder`, and the list, the command and the download page
leave out a file whose holder is hidden for the reader. Found by the
security audit of 2026-12-22. The review found a sibling: files a
requirement or a linked design references only by id have no holder yet
(#1104).
