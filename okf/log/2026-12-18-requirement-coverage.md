---
type: log-entry
date: 2026-12-18T14:50
kind: Code
---

`cargo xtask requirement-tests` prints the requirement coverage of the
release: per requirement group and in total, the tested criteria with
their share and the requirement IDs tested fully, partly or not at all
(`--gaps` lists the open gaps per issue). Found after the owner asked
whether every requirement is checked by tests: the OKR code of #98 and #99
had merged, but STR-01 to STR-10 stayed `gap` rows, because the pr-rules
exception for acceptance pages (#662) had not landed and code pull
requests dropped their `// req:` markers. Pull request #764 brought the
exception, the markers of STR-01, 03 to 06, 08 to 10 and ANF-11, a warning
for gap rows of issues with merged code (`--log`) and a check that fails a
gap naming a closed issue (`--closed`, in the CI once #635 replaces the
BRD-01 row). Coverage after #764: 158 of 308 criteria.
