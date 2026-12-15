---
type: Architecture
title: Integration and document workflows
description: API, MCP, n8n node and webhooks for external control, and a Jira-like workflow engine for documents; how they fit the automations (AUT) and the V3 zone.
tags: [architecture, api, mcp, n8n, webhooks, workflow]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:10:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Message of the owner in this thread, 2026-12-08 17:03 UTC
  - id: n8n-starter
    resource: https://docsearch.algolia.com/mcp/docs/repo/n8n-io/n8n-nodes-starter
    title: n8n nodes starter (custom nodes as TypeScript npm packages)
  - id: opendesk
    resource: https://docs.opendesk.eu/operations/architecture
    title: openDesk architecture, read 2026-12-08
  - id: n8nsso
    resource: activepieces.com page "n8n SSO Pricing - Which Plans Include It (2026)", a competitor's page
    title: n8n SSO pricing (competitor's page)
  - id: n8noem
    resource: https://docs.n8n.io/hosting/oem-deployment/token-exchange
    title: n8n OEM deployment, token exchange
---

# Requirements

Source of every **[E]**: [owner], 2026-12-08 17:03 UTC: "Die Plattform soll
sich leicht via API, MCP und n8n node ansteuern lassen und selbst eine
Workflow engine für Dokumente bereit stellen wie jira. Durch webhooks und
einer n8n Anbindung lassen sich auch komplexe Abläufe für externe Systeme
realisieren."

| ID | Requirement | Marker |
|---|---|---|
| INT-01 | Easy to control through an API. | [E] |
| INT-02 | Easy to control through MCP (also GRD-14). | [E] |
| INT-03 | Easy to control through an n8n node. | [E] |
| INT-04 | Webhooks, so that external systems can run complex flows (with n8n). | [E] |
| WF-01 | The platform provides its own workflow engine for documents, like Jira. | [E] |
| INT-05 | n8n is integrated smoothly: "Lässt sich n8n smooth integrieren? Das hätte ich gerne." (owner, 17:07 UTC) | [E] |
| ARC-01 | Like openDesk: continuous workflows through different views and focuses on a shared data base: "Ähnlich wie Opendesk wäre mir eine Integration von durchgehenden Workflows am liebsten durch verschiedene Sichten und Schwerpunkte anhand einer gemeinsamen Datenbasis." (owner, 17:07 UTC) | [E] |
| INT-06 | n8n is not reused but built: "Lass uns n8n selbst implementieren. Orientiere dich an deren Bedienkonzept und Komfort." (owner, 17:08 UTC). Supersedes the n8n parts of INT-03 and INT-05. | [E] |
| ARC-02 | Build everything ourselves except where reuse is explicit; e.g. no mail program of our own, but mail programs are connected for tickets: "Wir bauen aber alles selbst außer wo explizit nachgenutzt wird. Z.B. bauen wir kein Mail Programm, aber können diese einbinden für Tickets etc." (owner, 17:07 UTC) | [E] |

# Design [D]

Decided by Claude under the owner's delegation (16:49 UTC); overridable.

* **One command layer, three doors.** Every action is a command of a bundle
  (patterns, point 4). The REST API (OpenAPI generated from the routes), the
  MCP tools and the n8n node all call the same commands with the rights of
  the calling account; no door has an action the others lack.
* **n8n node (superseded by INT-06, kept as an option for others' n8n):** a TypeScript npm package `tools/n8n-node` built from the n8n
  node starter [^n8n-starter]; it is generated from the OpenAPI description, plus a
  trigger node that receives the platform's webhooks. Tested against a
  local n8n in CI [V]. Licence of n8n itself (fair-code, not OSI) [U]; the
  node only talks to our API.
* **Webhooks:** subscriptions per event type and organisation unit, signed
  payloads (HMAC), retries with backoff through the outbox, a delivery log.
* **Workflow engine (WF-01):** a bundle `workflows`. A workflow is data:
  states, transitions, per transition the roles allowed, conditions,
  validators and post-functions, like Jira workflows. It attaches to any
  DocType and to typed documents (tickets, requirements, service drafts).
  Transitions are pure functions over the document and the actor, so they
  are deterministic and testable.
* **Relation to the automations (AUT-01..12):** post-functions are the
  hook: a post-function runs either a built-in action, a JavaScript flow in
  the sandbox (AUT-06, AUT-07) or sends a webhook (INT-04). Approved flows
  stay deterministic (AUT-05); n8n is the place for flows that reach
  external systems.
* **Existing bundles:** `sla-workflows` (TKT-06..08) and `approvals`
  (ANF-04..06) build on `workflows` instead of their own state machines.

# openDesk as the model (ARC-01) [D]

openDesk joins separate products through one identity layer (Keycloak with
LDAP in Nubus), a portal, a central navigation bar fed by a portal API, and
an intercom service for silent login between frontends [^opendesk]. Our
case is simpler: most views are bundles of one platform over one data base
(per zone). Taken over:

* one OIDC identity provider for the platform and every reused tool;
* the platform's shell is the portal: one navigation for all bundles, and
  entries for reused tools (n8n, GitLab, Nextcloud) with the user's rights;
* reused tools reach the shared data only through our API, never the
  database.

# Reuse list (ARC-02) [D]

Explicitly reused, not built: GitLab (GRD-01), Nextcloud (GRD-04),
Exchange and mail programs such as Outlook (connected for tickets, no own
mail client), Penpot (ANF-10), Grafana (KPI-03),
uniGPT (GRD-14), ERPNext as an import source (Q11). Everything else is
built, including chat (CHT-01 "nichts nachnutzen").

# Own flow designer like n8n (INT-06) [D]

Superseded state below ("n8n, how smooth it can be") is kept for the record.

* **One engine, not two.** The flow designer is the user interface of the
  automation bundle (AUT-01..12): a flow is a graph of nodes on a canvas,
  stored as a versioned definition (JSON), executed by the same
  deterministic runner in the JavaScript sandbox (AUT-05, AUT-07). This
  answers AUT-08 ("code einsehbar, aber nicht im Vordergrund"): users see
  nodes; a code node shows the JavaScript to technicians.
* **Operating concept taken from n8n** (concept only, no code or design
  assets of n8n): canvas with drag and drop, node panel with search,
  triggers (webhook, schedule, platform event, workflow transition, mail
  in), data of each step visible after a test run, pinned test data,
  expressions referring to earlier nodes, execution list with replay,
  credentials managed apart from flows.
* **Nodes are tools (AUT-04):** every node declares its inputs, outputs,
  reversibility (AUT-11) and confidentiality class limits. Built-in first set:
  platform commands (generated from the command layer, so every bundle
  brings its nodes), HTTP request, webhook in/out, schedule, mail
  send/receive via the mail gateway, GitLab, branch/merge/loop, code
  (JavaScript), AI step with confirmation (AUT-03).
* **Approval:** a flow changes nothing in production use until the
  approval role approves it as a merge request (AUT-09); a dry run with
  dummy tools is required first (prototype assumption, now [D]).
* **Runs:** stop and ask on deviation (AUT-10), confirm irreversible steps
  at the start (AUT-12), replay backwards when all steps are reversible.
* **Zones:** one runner per zone; in V3 no node may reach outside the zone
  (no HTTP, no webhook out, no external AI).

# n8n, how smooth it can be (superseded by INT-06)

* **What works without limits [D]:** n8n runs as a container of the
  deployment (zone N); our node and trigger node are preinstalled; the
  platform creates the n8n credential for a user's API token, so a flow
  acts with that user's rights; the platform's navigation links into n8n;
  a workflow transition can start an n8n flow and an n8n flow can drive any
  command (INT-01..04).
* **Single sign-on into the n8n editor:** the free self-hosted community
  edition has e-mail and password accounts only; SAML, OIDC and LDAP are in
  paid plans (third-party comparison, 2026 [^n8nsso]) [U]. Without a paid
  plan the editor needs its own login. For most users it need not: they
  start and watch flows from the platform; only the people who build flows
  open the editor.
* **Embedding the editor in our pages:** n8n documents an OEM token
  exchange for embedding [^n8noem]; licence terms not checked [U].
* **Licence [U]:** n8n's Sustainable Use License allows internal business
  use; shipping n8n inside a product for other companies (GEN-01) may need
  a commercial agreement. The platform therefore runs without n8n; n8n is
  an optional component.

# Red-team

| # | Risk | Answer |
|---|---|---|
| I1 | Webhooks and n8n send data out of the platform; V3 data must not leave the V3 zone (SEC-02) | Webhooks and the n8n node exist in zone N only; a payload carries only fields of class V1/V2; V3 zone webhooks only to targets inside the zone, off by default |
| I7 | The flow designer is large (n8n has hundreds of integrations) | Engine, editor and a small node set first; HTTP and code nodes cover the rest; nodes come from bundles, so the set grows without central edits |
| I8 | Look-alike of n8n | Only the operating concept is followed; no code, icons or names of n8n |
| I2 | n8n flows are not deterministic and not reviewed (against AUT-05, AUT-09) | n8n acts only through API accounts with their own roles; changes made by n8n are audited as that account; approved deterministic flows stay in the sandbox |
| I3 | Two engines for the same job (n8n vs AUT flows) | Rule: internal, approved, reversible steps in AUT flows; integration with external systems in n8n |
| I4 | A workflow edited by a user locks documents in a state with no way out | The editor refuses a workflow with unreachable states or no path to a final state (deterministic check) |
| I5 | Webhook storms under 2,000 users | Outbox with rate limits per subscription; the load test includes webhook delivery |
| I6 | Token leakage of API and n8n accounts | Scoped tokens per account and organisation unit, expiry, no V3 scope in zone N |

[^n8n-starter]: n8n nodes starter.
[^opendesk]: openDesk architecture, docs.opendesk.eu/operations/architecture, read 2026-12-08.
[^n8nsso]: activepieces.com, "n8n SSO Pricing: Which Plans Include It (2026)", a competitor's page.
[^n8noem]: docs.n8n.io/hosting/oem-deployment/token-exchange.
