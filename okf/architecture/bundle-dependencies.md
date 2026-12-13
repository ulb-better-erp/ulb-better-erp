---
type: Architecture
title: Bundle dependencies and switches
description: A switched-off bundle switches off every bundle that needs it; what counts as a dependency and what is an optional integration (#268).
tags: [architecture, registry, switches, bundles, core]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T14:50:00Z }
---

# Rules

* **[E]** Every bundle stands on its own except for its hard dependencies
  (owner, 2026-12-10: tickets and mail run without the Kanban board, the
  board without tickets; work items need GitLab).
* **[V]** A bundle is on only when it and every bundle of its
  `depends_on` closure are on, for the instance and for the space
  ([registry](/architecture/registry.md) switches).
  `ulb_core::registry::is_on` takes the dependency lookup
  `registry::depends_on`, so no caller can forget it; `registry::switches_of`
  (one bundle's rows) is gone. A stored switch of the dependent stays as
  it is.
* **[V]** The refusal names the dependency: "bundle `work-items` is
  switched off: it needs `gitlab-sync`" (`ulb_core::registry::first_off`).
  `GET /api/registry` adds `off_by`; `bundle:list` shows
  `off (needs gitlab-sync)`.
* **[V]** `BundleEntry::depends_on` lists only what a bundle cannot work
  without. An integration that adds a feature is an optional use: the
  caller asks `is_on` for the other bundle and hides or refuses only that
  feature. The column "Depends on" of [bundles](/architecture/bundles.md)
  is the build order the queue reads, not the run-time dependency.
* **[V]** Tickets has no run-time dependency: work items from a ticket
  (#51, #53) need work-items, mail intake (#49) needs mail-gateway,
  deadlines from flows need sla-workflows; each is an optional use (to
  confirm with the owner).
* **[V]** Chat mails a mention only while mail-gateway is on and has
  SMTP (#29); without it, mentions stay in-app.
* **[V]** Work items show files only while files is on in the team's
  space, and a thread only while chat is on there (#22).
* Cost: every switch check reads all rows of the small `bundle_switches`
  table (one query); cache when the load test shows a need.

# Red-team

| # | Risk | Answer |
|---|---|---|
| D1 | A bundle stays on while a bundle it needs is off and calls into it (500, or writes through a switched-off bundle) | `is_on` walks the `depends_on` closure; generic test `a_switched_off_bundle_switches_off_exactly_the_bundles_that_need_it` switches off every registered bundle in turn and checks every command, tool and view of every bundle |
| D2 | A space switch of a dependency is ignored for its dependents | `a_space_switch_of_a_dependency_holds_for_its_dependents_in_that_space` |
| D3 | A caller reads only its own bundle's switches | `switches_of` removed; `is_on` needs the lookup; unit tests in `crates/core/src/registry_tests.rs` |
