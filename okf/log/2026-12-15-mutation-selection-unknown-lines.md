---
type: log-entry
date: 2026-12-15T16:00
kind: Fix
issues: []
---

The test selection of the mutation run now runs every test program for a
mutated line that coverage does not know (a constant, a body a macro hides,
a `#[path]` module), and maps the coverage of binaries that tests start
([CI](/ops/ci.md)). Four files of the second release run had mutants that
ran against no test because of it.
