---
type: log-entry
date: 2026-12-19T01:50
kind: Decision and code
---

Requirement tests carry their criterion as a tag in the test name, with
the fingerprint of the criterion's wording: `@KPI-04.2:f509` in a
Playwright title, `_req_kpi_04_2_f509` at the end of a Rust feature test.
The owner decided this on 2026-12-18 instead of `// req:` comment markers,
and instead of Gherkin. From Gherkin he kept one advantage: a change of
the criterion in okf invalidates its tests until they are read against the
new sentence and tagged again. A test carries one tag, so each aspect has a
test of its own that goes red alone. Every criterion is one checkable
sentence (actor, action, expected result).

Only a test that ran green proves its criterion. The CI job "Requirement
results" (`cargo xtask requirement-results`) reads the libtest output and
the Playwright JSON reports of the run. Pull request #790 migrated the 265
markers. 124 criteria keep a test of their own. 12 had shared their only
test with a sibling criterion and are `gap #783` now. The owner also
agreed on a release gate (every criterion of the release scope on
`test`) and a warning for end-to-end tests with nearly the same sequence of
pages and calls, so that a test written twice because its tag was missing
shows up. Finding duplicates through the mutants a test kills waits for
the time after release 1 (#789).
