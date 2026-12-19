---
type: log-entry
date: 2026-12-18T01:55
kind: Decision and code
issues: [596, 724]
---

A branch name a fork chooses is never trusted (#596, PR 723). The
mutation job no longer read `github.head_ref` since #712, but ci.yml
still passed it unguarded to `pr-rules`, which exempts `release/` and
`renovate/` from every pull request rule. The three reads now take the
branch only when the head repository is this one; a fork counts as an
unknown branch, as in the merge queue. Generic check: the test
`no_workflow_trusts_a_branch_name_from_a_fork` in
`crates/xtask/tests/workflows.rs` requires the head-repository guard in
the same expression as any `github.head_ref` or
`pull_request.head.ref/label` read, and for `workflow_run.head_branch`
the head-repository guard or a push/schedule event; `GITHUB_HEAD_REF` is
forbidden. Decided without the owner: a test instead of a new xtask
command (no change to the shared `main.rs`); no author check beyond the
existing release-app check of `version-change`. Hardening of the test
(guard position, other spellings, scripts): #724.
