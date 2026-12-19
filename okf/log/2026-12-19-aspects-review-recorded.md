---
type: log-entry
date: 2026-12-19T02:00
kind: Decision
issues: [779]
---

The split of a requirement into aspects is judged by reading its text;
until now nothing recorded that the judgement was made, or noticed when
the text changed afterwards. Decided without the owner: every requirement
file carries `x-ulb-aspects`, `open` or the fingerprint of its reviewed
text and criteria, and a stale fingerprint fails the requirement check
([acceptance](/requirements/acceptance.md)). The rule of one test per
aspect itself came with PR 784.
