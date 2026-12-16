---
type: log-entry
date: 2026-12-16T21:30
kind: Decision and code
---

A bundle slice edits no list that grows with every bundle: all declared
bundles have a stub crate and their line in the root `Cargo.toml` (V3
crates optional), German texts are one file per area in
`resources/js/i18n/de/`, demo rows are pinned per demo set and the root
roles' permissions are checked against the inventory.
`tests/bundle_declarations.rs` keeps it so. Reason: five parallel lanes
queued one after another on `Cargo.toml`, `Cargo.lock`, `de.ts` and
`role_permissions.txt` ([bundles](/ops/bundles.md)).
