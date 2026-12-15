---
type: log-entry
date: 2026-12-15T09:30
kind: Fix
issues: []
---

The test selection of the mutation run found the mutated file by the
marker text alone and sometimes took the file that only names the marker;
63 files of the release run fell below their floor that way. It now takes
the one marked file that differs from the checkout ([CI](/ops/ci.md)).
