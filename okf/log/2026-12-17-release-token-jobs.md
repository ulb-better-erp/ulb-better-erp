---
type: log-entry
date: 2026-12-17T22:00
kind: Decision and code
---

The release app token (issue #593) is now scoped with `permission-*` and
made only in jobs that run no build code: the release workflow has the jobs
`prepare` and `pull-request`, `publish` and `release`, handing over a git
bundle and the notes as artifacts. `cargo xtask workflow-tokens` checks
every workflow for this class of error. Decisions taken without the owner
(he may revise): no `workflows` permission for the token (the force push of
`release/<version>` only reuses workflow files already on `main`); the build
jobs keep `environment: release` for the `RELEASE_APP_ID` skip check, to be
split into a gate job later if needed. See [release](/ops/release.md).
