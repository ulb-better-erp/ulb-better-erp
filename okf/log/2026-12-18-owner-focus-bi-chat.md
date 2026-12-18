---
type: log-entry
date: 2026-12-18T13:40
kind: Decision and code
issues: [369, 373, 467, 700, 760]
---

The owner on 2026-12-18: "setze einen fokus auf die BI plattform
funktionalität und den chat. das sollte jetzt aufgesetzt werden und auf
jedenfall im release 1 da sein" and "mach das jetzt erstmal fertig,
priorisiere das." New label `fokus` (with `prio:hoch`) on the BI platform
issues (#373 and its slices, #369 which #415 needs, #700-#703) and the
chat issues (#457, #467-#474, #321-#323, #760-#762); `gespräch` removed
from #700-#703 and #761, since they belong to release 1. PR 757 puts
`fokus` right after the CI repairs in `cargo xtask queue`, offers it also
while the nightly is red, and lets it skip the wait for open issues of
the bundles it depends on (BI waited for software-catalog #341/#602, chat
for every open core issue). Decided without the owner: security bugs come
after the focus; the explicit blockers and "Geklärt" still hold.

Same day, PR 757 also aligned `.github/rulesets/main.json` with the live
ruleset: the owner dropped the code scanning rule, because the nightly's
CodeQL configurations (`mutation.yml:analyze/…`) blocked every green pull
request outside the merge queue since 02:41 UTC.
