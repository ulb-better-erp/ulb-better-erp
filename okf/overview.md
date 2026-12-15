---
type: Specification
title: ULB-BETTER-ERP - overview and legend
description: Purpose, scope, sources and the legend of the markers for the requirements analysis.
tags: [overview, requirements, legend]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:00:00Z }
sources:
  - id: req
    resource: /requirements/source-2026-12-08.md
    title: Anforderungen Stakeholder- und Workflow-Plattform (ULB), Stand 08.12.2026
  - id: ref
    resource: https://github.com/nova-imperium-game/nova-imperium/tree/aef2f4dd
    title: Reference project nova-imperium, main at aef2f4dd
  - id: ref-summary
    resource: owner upload so-arbeiten-wir.md, not in the repository
    title: Nova Imperium - so entwickeln wir (summary of the reference setup)
  - id: okf
    resource: https://github.com/open-knowledge-format/open-knowledge-format/blob/dfef2d1/SPEC.md
    title: OKF v0.3 (checked at dfef2d1, 2026-12-15; v0.2 until then)
---

# Purpose

An internal platform of a scientific library (ULB), started for its
software engineering department. Since 2026-12-08 **[E]** the library wants
to manage its internal processes and its institutes with it, as a two-tier
library system (ORG-01, [Conflicts](/requirements/conflicts.md) C17). It
replaces three tools:

* **Jira**: tickets, work items, boards (modules 1, 2, 7 of [req]).
* **Confluence**: wiki and documentation (module 3 of [req]).
* **SAP**, configurable like ERPNext through DocTypes: capacity planning,
  personnel, training, skills, rooms and buildings, telephony **[E]**
  (owner, 2026-12-08, [ERP scope](/requirements/erp-scope.md)). Still out:
  costs (GRD-12); assets (GRD-13, but see C14).

GitLab stays the development platform and the store of work items; the
platform edits them through its own decisions and actions. The platform
acts as a ticket system and speaks SMTP and Exchange itself (owner,
2026-12-08).

# Legend of the markers

Same legend as the reference project ([ref], `okf/overview.md`):

* **[E]** Decision: explicitly stated by the owner, with source.
* **[V]** Proposal: by the assistant, not confirmed.
* **[U]** Unverified: a claim not proven yet, or a reading of an ambiguous
  statement.
* **[D]** Delegated decision: decided by Claude because the owner handed the
  open questions over (owner, 2026-12-08 16:49 UTC: "Auch entscheidest du
  die Fragen die offen sind."). Binding like [E] for the build, but the
  owner can override it at any time; it is not the owner's own decision.

An "E" in [req] is a requirement the owner decided in the concept phase
(26.-27.11.2026, review rounds 1-22). An "E" from 2026-12-08 is a statement
of the owner in this project.

# Fixed key points

* **[E]** Implementation in Rust with Laravel for Rust, even though it is
  beta (owner, 2026-12-08, https://laravel.com/rust/docs/installation). Its
  default client is Inertia + React + TypeScript
  ([Rust stack](/architecture/stack.md)).
* **[E]** MCP interface and a package for AI to drive the web client and
  see the effect in a Playwright browser (owner, 2026-12-08; GRD-14).
* **[E]** Production operation is allowed from the first release
  candidate on (owner, 2026-12-14: "Aufheben."); it lifts the earlier
  "only available in a test environment" (owner, 2026-12-08). Real personal
  data only once the privacy notice, imprint and retention of #271 are in
  place [V].
* **[E]** Documentation as an OKF bundle; deterministic tests, mutation
  tests, Playwright e2e; CI/CD on GitHub, repository `ulb-better-erp/ulb-better-erp`
  (owner, 2026-12-08).
* **[E]** Small core, large feature bundles with explicit dependencies;
  patterns for fast iteration and few merge conflicts (owner, 2026-12-08).
* **[E]** Must hold thousands of concurrent users (owner, 2026-12-08).
* **[E]** Claude merges a pull request when its CI is green; every error,
  every new insight and every new requirement ends up as a test or a
  deterministic tool in the CI (owner, 2026-12-08 17:19 UTC: "Du mergst bei
  grünem CI. Jeder Fehler, jede neue Erkenntnis oder neue Anforderungen
  gehen in einem Test oder deterministischen Tool in der CI auf."). Never on
  red, never with a skipped gate.
* **[E]** The setup of nova-imperium is the model (owner, 2026-12-08:
  "Dort siehst du wie ich das Setup haben möchte").
* **[E]** User interface German (SVC-08, UX-06 [U] for the whole UI);
  code and docs English as in [ref] **[V]**.
* **[U]** The repository `ulb-better-erp/ulb-better-erp` is public and empty
  (anonymous clone worked, no commits, 2026-12-08). A public repository
  must not hold names, internal hostnames or personal data of the ULB.
