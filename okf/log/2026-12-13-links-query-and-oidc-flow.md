---
type: log-entry
date: 2026-12-13T01:00
kind: Fix
issues: [345]
---

Two tests from the parallel group B attempt (closed duplicate PR 353): the
link query of the references (now `links_touching`) returns exactly the
links with an id at one end, also among ids that share a prefix or a
number, so the `&` to `|` mutant is caught and no longer excluded as
equivalent; and the whole OIDC code flow runs against a stand-in token and
user-info endpoint.
