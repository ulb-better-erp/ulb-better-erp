---
type: log-entry
date: 2026-12-22T16:40
kind: Fix
issues: [1014]
---

A page never names a prop the shell shares. The pages of BI and
requirements sent their own `spaces`, which replaced the navigation's list,
so spaces vanished there. The props are renamed and `tests/page_props.rs`
reads every `props!` against the shared keys (PR 1024,
[page](/architecture/shell.md)). Found by the usability audit of
2026-12-22, which filed #1015 to #1022. Decided without the owner [D].
