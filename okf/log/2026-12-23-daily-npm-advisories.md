---
type: log-entry
date: 2026-12-23T01:05
kind: Fix
issues: [1030]
---

The daily dependency check runs every advisory check of the CI. An advisory
on es-toolkit (GHSA-mc5p-3gj7-h877) turned every pull request red on
2026-12-22 while `main` did not change; PR 1031 raised the package. The
daily run had asked only `cargo deny`; it now also runs `npm audit` and Trivy
on the lock files, and `crates/xtask/tests/daily_advisories.rs` compares it
with `ci.yml` (PR 1032, [CI](/ops/ci.md)). Decided without the owner [D].
