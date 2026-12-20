---
type: log-entry
date: 2026-12-20T07:00
kind: Decision and code
issues: [882, 888]
---

Every command's input is checked against its input schema on both doors
(#882, PR 887): `422` with German field errors that never repeat the value,
`404` for a path parameter outside its rule, null and blank text left to the
command, a start check that refuses unenforced keywords and `uniqueItems`
without `maxItems`. Decided [V] without the owner, overridable. Details and
risks R15, R16 on [registry](/architecture/registry.md); follow-ups in #888.
