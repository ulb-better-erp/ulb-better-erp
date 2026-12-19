---
type: log-entry
date: 2026-12-19T08:10
kind: Decision and code
---

A release goes only when every row of its scope on the acceptance pages
is `test`. The owner agreed on 2026-12-18. Pull request #816 added
`cargo xtask release-scope`. The release checks run it before a release
pull request is prepared, and the CI runs it on that pull request, also in
the merge queue. Previews of `main` are not held back. On 2026-12-19, 207
criteria are still gaps, so no release goes out until they close. The
same pull request warns about duplicate candidates: a tagged end-to-end
test and another one with nearly the same pages and calls (GitHub
annotation for the nightly review).
