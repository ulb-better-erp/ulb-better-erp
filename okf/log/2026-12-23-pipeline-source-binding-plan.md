---
type: log-entry
date: 2026-12-23T09:30
kind: Decision
issues: [604]
---

Plan for #604: a pipeline source is bound to the command its path names,
so its class comes from what the answer carries, not only from the
declared services ([page](/architecture/bi-pipelines.md), P15). Decided
without the owner [V], designed with Fable: a `SourceOf` declaration next
to each `GET` command that may be a source, the class is the highest of
the command's and the declared services' classes, a stored version that
breaks the rule is left out like #866. #1041 was the same gap and is
closed as a duplicate.
