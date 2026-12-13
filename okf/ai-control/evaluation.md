---
type: Policy
title: Evaluation against the requirements
description: How what the AI sees is turned into verdicts per requirement ID, which verdicts are deterministic, and how findings become tests.
tags: [ai-control, evaluation, requirements, findings]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:30:00Z }
sources:
  - id: map
    resource: /requirements/map.md
    title: Requirements map (module to bundle)
  - id: ref
    resource: so-arbeiten-wir.md (nova-imperium summary, uploaded 2026-12-08)
    title: Reference way of working - findings caught by a failing deterministic test first
---

All entries are **[V]** unless marked.

# Principle

* **Oracle and actor are separate.** The AI acts and observes; the verdict
  comes from a deterministic check. An LLM never marks a requirement as met.
* Three verdict kinds, never mixed:

| Kind | Decided by | Example | Gates |
|---|---|---|---|
| **Functional** | catalog check, deterministic | BRD-04 WIP limit blocks a 4th card in a column with limit 3 | yes |
| **Performance** | measured budget | TKT-04 ticket view interactive within budget [U: number not set] | yes, once the owner sets the budget |
| **Judgement** | AI review, labelled as opinion | UX-01 "so einfach wie Businessmap" | never; goes to the owner as a proposal |

# Check catalog

* Location: `e2e/checks/<bundle>/<requirement-id>.<n>.ts`, one file per
  acceptance criterion, so parallel bundle work does not collide.
* Each check declares: requirement ID, bundle, seed set, personas, steps
  (driver calls), and assertions on **three views**:
  1. the UI (ARIA snapshot of the actor),
  2. the domain (product MCP read with the actor's rights),
  3. the side effects (mails in the Stalwart sink, GitLab calls, events).
* A check passes only if all three agree. UI and domain disagreeing is its
  own finding kind (`ui-domain-mismatch`).
* Rights are checked from both sides: a persona that must not see
  something (RCH-02 "Dezernat sieht keine Team-Details", KAP-07) gets a
  negative check in UI **and** in the product MCP.
* **DocTypes:** for each DocType in a seed set, generic checks are
  generated (create, read, update, field-level permission per role, both in
  UI and product MCP). A DocType added by users at run time gets the same
  generic checks in Explore mode.
* **Organisation scope (ORG-01):** every rights check runs with a persona
  in one organisation unit and a negative twin in a sibling unit.
* **Channel parity (INT-01..04):** a generated check runs the same
  command through UI, REST API and product MCP (n8n node: through the REST
  API it calls) on three identical envs and compares resulting state and
  audit entry; any difference is a finding. Webhook payloads are checked to
  carry only V1/V2 fields and to exist only in zone N.
* **Anonymous persona:** every seed set has a persona without sign-in; it
  must see V1 (open data) only and nothing of V2 (default class, intranet),
  checked in UI, product MCP, search and badges.
* **Confidentiality classes:** an artifact flagged "möglicherweise V4" is
  hidden for every persona except the review role; generated negative
  checks in UI, product MCP, search and badges ([Zones](/architecture/zones.md)).
* Checks are Playwright specs, so the same file runs in CI without an AI.
* A meta test fails if a requirement marked "entschieden" in the map of an
  enabled bundle has no check. Ratchet file `ratchets/requirements-without-check.txt`,
  as nova-imperium ratchets work.

# Explore mode: what the AI looks for

Given a bundle, the agent gets the requirement texts (IDs and stories only)
and the personas, and tries the flows as each role. It records a finding
when:

| Finding kind | Meaning |
|---|---|
| `requirement-mismatch` | the app does something a requirement excludes, or misses what it demands |
| `ui-domain-mismatch` | the UI shows other data than the product MCP returns for the same person |
| `rights-leak` | a persona sees or changes what its role must not |
| `error` | console error, CSP violation, failed request, 5xx |
| `slow` | a step over its budget |
| `dead-end` | a flow cannot be finished from the UI (UX-05) |
| `ux-opinion` | judgement only, never gating |

# From finding to test

1. `finding_record` stores the journal slice as a replay script.
2. `finding_replay` runs it on a fresh env. Does not reproduce: the finding
   is dropped as noise and counted (metric: AI false-finding rate).
3. Reproduces: a Playwright check is written that fails; it is reduced to
   the fewest steps and actors.
4. Issue in GitHub with the check name, requirement ID and the failing
   output. No persona names beyond the seeded ones, no screenshots with real
   data (seed data is invented, conflicts C9).
5. Fix PR makes the check pass. The check stays in the catalog.

# Report per run

`runs/<run-id>/report.md` (OKF-free, not committed) and a summary line per
requirement: `pass | fail | no-check | judgement`, with links to traces.
The nightly run publishes the table as a CI artifact.
