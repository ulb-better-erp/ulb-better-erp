---
type: log-entry
date: 2026-12-22T04:00
kind: Decision and code
issues: [825, 760]
---

The agent answers an `@` mention in a space chat or thread (slice 4a, PR 859)
against a `Provider` trait; without an installed provider it says it is not
reachable. The answer flow claims each mention once, checks the bundle
switch and the asker's rights again in the job, hides every person name in
the context, and lets chat text, instructions and tool results reach the
provider only up to its cleared class. Tokens are checked before and
recorded after each provider call, and every offered tool call costs 500.
Abuse rows A13 to A16 now name their tests ([page](/architecture/ai-agent-answering.md)).
Parallel mentions can overshoot the day by about one reply, which 4b
closes by reserving tokens. Decided without the owner [V].
