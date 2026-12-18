---
type: log-entry
date: 2026-12-17T21:55
kind: Decision
---

A claim (`status: in arbeit`) whose "Part of #N" pull request has merged,
with no pull request open any more, no longer holds a builder slot of the
work loop ([appointments](/ops/appointments.md)). On 2026-12-17 four of five
slots were held this way for up to 15 hours (#591, #592, #595, #663), so the
loop started nothing. The label comes off when the pull request merges: a
requirement issue waits for acceptance, a finding or slice issue is closed or
offered again for its documented rest, a `blocks-ci` nightly issue waits for
the next nightly. Until `cargo xtask queue` checks this itself (#715, with
regression tests), the work loop compares every claim with the merged pull
requests before it counts free slots.
