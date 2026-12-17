---
type: log-entry
date: 2026-12-17T05:40
kind: Decision
---

[Way of working](/ops/way-of-working.md) records the one exception to
"docs and code apart" that pull request #662 adds to `cargo xtask
pr-rules`: the acceptance pages may change together with the tests whose
criteria they flip from `gap` to `test`, because `requirement-tests` only
passes when both land together. Other `okf/` pages stay docs-only.
