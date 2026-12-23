---
type: log-entry
date: 2026-12-23T12:00
kind: Decision
issues: [1091, 346]
---

The queue offered only focus packages for days while builder places were
free: the Renovate job of `dependencies.yml` stays red until the owner
installs the app (#346), and the queue read that as a red nightly. Built
focus issues that only wait for acceptance still counted as work. Decided
under the owner's delegation of 2026-12-16 (PR 1092): a run whose only
failed jobs are owner jobs (`owner_waits.rs`) is not red while their
`frage-owner` issues are open; the new label `status: abnahme` (built,
waits for acceptance) takes an issue out of the work. The owner may revise.
