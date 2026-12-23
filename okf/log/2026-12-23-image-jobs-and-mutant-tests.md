---
type: log-entry
date: 2026-12-23T03:30
kind: Decision and code
issues: [667, 758]
---

The images of both zones build side by side and their size is checked
right after the build (PR 1028): 33 minutes instead of 34 to 51. A
warning below 300 kB of room shows growth before a pull request fails;
the budget itself stays the owner's decision.

Every mutant in a function tests execute must get a test of its own
package; the test map checks it in the nightly and in the merge queue
(PR 1033). The three mutants of #758 had run their tests, in less than a
second. Pages: [image](/ops/docker.md), [CI](/ops/ci.md).
