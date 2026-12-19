---
type: log-entry
date: 2026-12-19T23:30
kind: Decision and code
issues: [824]
---
Slice 3 of CHT-09 (#824, PR 847) is merged. The agent's tools are the admin's allow-list, cut to the commands the asking account may run and to bundles that are switched on. A `GET` runs through `registry::execute` with the asker's rights, any other method only becomes a proposal. Every call is logged without values; 5xx failures are logged as `tool.failed`; unknown names the model made up stay out of the append-only log unless they are shaped like a command name.

Decided without the owner: the Opus final check found nothing that blocks the merge. Two items are carried into slice 4 (#825): the clearance class of tool results before they go to a provider, and a cap on tool calls per person and day. Slice 5 (#826) confirms a proposal with the confirmer's rights.
