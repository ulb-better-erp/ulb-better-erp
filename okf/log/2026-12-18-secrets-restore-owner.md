---
type: log-entry
date: 2026-12-18T21:15
kind: Docs
---

Since #598 secret files are handed out per consumer (0400 for the app
user, 0440 for the groups of PostgreSQL and of redis/live) and
`secrets:init` resets mode and group at every start, failing closed when a
file belongs to another user. [ops/demo-and-maintenance](/ops/demo-and-maintenance.md)
now says to restore the secrets volume with owner 65532, and
[ops/docker](/ops/docker.md) describes the modes and the new rules of
`cargo xtask compose-secrets` instead of the old mode 0444.
