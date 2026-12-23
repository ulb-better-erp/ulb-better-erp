---
type: Architecture
title: Data access by confidentiality class
description: How the data confidentiality class of a service decides which external systems it may be connected to and who sees its BI data and metrics; clearance keys, connections, datasets, slices and abuse potential.
tags: [architecture, security, confidentiality, permissions, integrations, metrics, bi]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-13T18:00:00Z }
sources:
  - id: owner-1734
    resource: project thread, 2026-12-13 17:34 UTC
    title: "Und die Anbindung an dienste und die Anzeige der bi Daten werden anhand der Daten Vertraulichkeit definiert. Heißt wir brauchen ein Recht ausführliches rechte system."
  - id: owner-1704
    resource: project chat, 2026-12-13 17:04 UTC
    title: Vertraulichkeitsklasse per service, separately for data, software code and documentation (software catalog, Q13)
---

# Requirements

| ID | Requirement | Marker |
|---|---|---|
| DAC-01 | Connecting the platform to services (integrations) is defined by the **data** confidentiality class of the service: "die Anbindung an dienste ... werden anhand der Daten Vertraulichkeit definiert" ([owner-1734]) | [E] |
| DAC-02 | The display of BI data is defined by the data confidentiality class ([owner-1734]) | [E] |
| DAC-03 | This needs a fairly detailed permission system: "wir brauchen ein Recht ausführliches rechte system" ([owner-1734]) | [E] |

Related: SEC-01..09 ([zones](/architecture/zones.md)), roles and RCH-02
([roles](/architecture/roles.md)), KPI-01..05 (metrics only for the
department head until released, [map](/requirements/map.md)), INT-01..06
([integration workflows](/architecture/integration-workflows.md)), CAT-04
and the three confidentiality classes per service
([software catalog](/architecture/software-catalog.md)).

# Terms

* **Data class of a service**: the catalog field that `governs: data`
  (bundled: `confidentiality_data`, V1..V3, V4 refused). Since DAC-S2
  (#368) it governs: `app::bundles::software_catalog::data_class::data_class`
  reads it, V2 without an entry or a value; a change is announced to every
  `DataClassListener` in the storing transaction.
* **Connection** (Anbindung): one external system the platform exchanges a
  service's data with, in either direction: a Grafana instance, a GitLab
  instance, a mail server, a webhook target, an AI client over MCP, a
  flow's HTTP step.
* **Dataset**: what a BI view shows (a metric, a panel, a report). It names
  the services it is computed from.
* **Clearance**: the class a person may read for a unit's services.

# Design [V]

Proposed by Claude, consistent with the zone design [D] and the role model
[D]; the clearance model is the owner's decision (section 5).

## 1. One rule set, pure, in core

`ulb_core::zone::data_access` (no framework) holds every rule below as a pure
function; bundles only call it. Same input, same answer; each rule has a
property test over all classes and generated trees.

## 2. The class of data that moves or is shown

* A dataset's class is the **highest** data class of its source services
  (`dataset_class`). A dataset without a source service is refused at
  registration, so nothing escapes the rule by naming no source.
* A service without a catalog entry or without a data class counts as V2
  (the platform default: nothing becomes public by omission).
* The zone decides first: a class the zone does not admit (V3 in zone N)
  is never read, sent or shown there (`Zone::admits`). V4 never.
* The class can only be lowered through a classified view (SEC-09): a
  definition with aggregation over at least 5 people, released with four
  eyes, versioned, lineage kept. No other path lowers it.

## 3. Connections (DAC-01): no transfer above the clearance of the target

* Each connection is a row: kind (`grafana`, `gitlab`, `mail`, `webhook`,
  `mcp-client`, `flow-http`), address, and **cleared up to** a class
  (default V1 for a new connection). Raising the clearance needs the key
  `data_access.connections.clear` at the root **and** a second person's
  approval (four-eyes, approvals bundle); lowering needs only the key.
* A service may be linked to a connection only when its data class is not
  higher than the connection's clearance (`may_transfer(data, cleared,
  zone)`). The rule is checked when the link is made **and again at every
  transfer** (outbox send, sync pull, webhook delivery, MCP answer), so a
  later change of a class takes effect at once.
* If a service's data class is raised above a linked connection, or the
  connection's clearance is lowered, the link is **suspended**, not
  deleted: no transfer, shown as a problem on the service page and in the
  connection list, an event in the history. It resumes when the classes
  fit again.
* Every outgoing outbox kind and every inbound sync declares which
  connection kind it uses. As built, the declaration is the required field
  `connection` of `OutboxHandler` and `Webhook` and a `ScheduledFlow` next
  to every job (see "Built" below), not a separate `DataFlow`; the tests
  `every_handler_declares_its_connection_and_the_known_kinds_are_listed`
  and `every_job_declares_its_flow_and_external_ones_ask_first` keep a new
  integration from bypassing the rule.
* AI clients over MCP are connections too: an MCP answer carrying service
  data obeys the same rule as a webhook.

### Built: outgoing deliveries (#369, first part) [V]

* `OutboxHandler` has a required field `connection`
  (`app::outbox::Connection`): `Internal`, or `External { kind, carries }`
  with the connection kind and the class of the data the handler sends. A
  handler without it does not compile; `outbox::check` refuses an invalid
  kind and a handler that carries V4.
* Before every delivery `app::outbox::connections::held` compares
  `carries` with the kind's clearance (`may_transfer`). An entry above it
  is not sent: it stays in the outbox as a retry with the error `held: ...`
  and goes out once the clearance fits (or fails for the operator after the
  retry schedule).
* Table `data_connections` (one row per kind). A kind without a row is
  cleared for V1. GitLab and mail start at V2 (`connections::START`, not rows: a restore needs empty tables after migrate), so existing
  deliveries continue.
* Commands `data_access.connections.index` (`GET /api/data-connections`)
  and `data_access.connections.clear` (`PUT /api/data-connections/{kind}`),
  key `data_access.connections.clear` at the root. Raising: the first call
  is a request, the same class by another key holder applies it; lowering
  applies at once. Who asked is never listed (RCH-02). [V] As built, the
  table has one row per kind and no address column (one configured
  system per kind), and the second person is this request and confirm
  pair, not the approvals bundle.
* **Incoming data (second part):** every queued job declares a
  `ScheduledFlow { job, connection }` next to itself; an external job
  calls `connections::admit("<its name>")` first and reads nothing while
  held (logged). Every webhook declares its `connection` (required field
  of `Webhook`); a call while held answers `404`, like a switched-off
  bundle; GitLab does not send it again, so a push to the pipelines
  repository during a hold is not imported: push again once cleared. A
  pipeline import already queued fails and runs again (backoff, for 24
  hours, a day inside the push-event window) instead of dropping
  the push (#424). The test `every_job_declares_its_flow_and_external_ones_ask_first`
  scans `src/` for `#[job(name = ...)]`, so a new job cannot skip it.
* **Configured kinds (#415, planned):** kinds that come from configuration, not
  from a handler (one `llm-<name>` per LLM provider of the BI platform,
  and `bi-warehouse` for what Airflow loads into the warehouse, #376),
  are registered with `connections::KindSource`; `every_kind()` lists them
  with the handlers' kinds, and the two commands above treat them alike
  (start V1, raise by two persons).

### Built: links per service, MCP answers, the page (#369, second part) [V]

* Every connection kind declared anywhere (outbox handler, job, webhook,
  MCP door) is listed and clearable. Before, a kind declared only by a job
  (`grafana`) answered `404` on `clear` and could never be cleared
  (`every_declared_connection_kind_is_listed_and_clearable`).
* Table `data_connection_links` (kind, catalog service, suspended since,
  reason; no person). Commands `data_access.links.index`, `.store`,
  `.destroy` (key `data_access.connections.clear` at the root, REST and
  MCP). A link is made only while `may_transfer(zone, data class of the
  service, clearance)` holds, so never V3 in zone N.
* A raised data class (a `DataClassListener` in the storing transaction)
  or a lowered clearance (the `clear` command) suspends every link above
  it, never deletes it, and stores why and since when; it resumes when the
  classes fit. Every transfer decides live
  (`connections::links::held_for`: kind clearance, then link, then the
  service's current class), never from the stored state.
* Grafana reads only the services linked to it whose class fits; a held
  service's last values carry the hold reason as their problem.
* The MCP door is the connection `mcp-client`. It starts at V2 like gitlab
  and mail, since the door was open before the rule. A command that answers
  data of one catalog service declares a `ServiceAnswer` and is held at
  that service's class (test: every command with `{namespace}/{name}` in
  its path declares one). Every other command counts as V2. A read runs
  first, so a hidden service still answers `404` on both doors; a write is
  refused before it runs. REST is the platform's own interface, not a
  connection.
* Page `/data-connections` for the key holders (its navigation entry is
  gated, `NavGate`); the catalog page shows a suspended link as a problem
  and the catalog list counts them. Demo set `core-connection-links`
  (OPAC linked to gitlab and, suspended, to grafana). Scenario
  `connections-clearance` with the persona `org-admin`, which the scenario
  runner can now play.

### Built: MCP lists, catalog merge request, history (#369, third part) [V]

* **MCP lists (#835):** catalog metadata of a service counts as its data
  class. Over MCP no answer names a service above the clearance of
  `mcp-client`: a list declares a `ServiceList` (an entry naming any held
  service, or none readable, is left out), a single answer a
  `ServiceCorrection` (also after a write: an edit answers the page). The
  catalog list is made again without the held services, so its total,
  facets and source conflicts do not name them, and a kept entry loses a
  `part_of` or owner that names one; the page drops such relations and its
  file (`yaml`) is `null`. Covered: catalog list, page and metadata edit,
  search, `data_access.links.index`, `metrics_reports.index`. One snapshot
  of the held services per call. REST stays unfiltered. Open: BI datasets,
  models, pipelines, query and released reports, which hold V3 only in
  zone V3, where CI does not yet run these tests (#848).
* **Catalog merge request (#834):** `gitlab.catalog.merge-request` asks
  `held_for(gitlab, service)` before any contact and waits while the
  service is not linked or its class is above the gitlab clearance; the
  change shows the reason. The catalog read links an entity of a GitLab
  project (also the demo's `gitlab:9101`) to `gitlab` once, when it first
  stores it, and only while `may_transfer` holds; a link a person removed
  is not made again for a known entity (an entity removed from GitLab and
  read again counts as new). A held change retries by the outbox's policy
  (about an hour), then needs `outbox:retry` after linking.
* **History (#833):** catalog entities are the artifact type `CE` of the
  event log; the entity page names its `CE-<id>`. Suspending or resuming a
  link appends `connection.suspended` (after: kind, reason) or
  `connection.resumed` (before: kind, reason; after: kind), actor system,
  in the same transaction as the link's new state. The ID stays while the
  catalog holds the entity; removed and read again, it gets a new ID and
  the old history is no longer readable. Flagging `CE` V4 is refused with
  `422` until the catalog's doors check flags (#860).

## 4. BI display (DAC-02): who sees a dataset

A dataset is shown to a viewer only when **all** hold:

1. the zone admits the dataset's class;
2. for **every** source service, the viewer's clearance on its owning
   unit is at least that service's class (section 5), and no narrowing of
   the service leaves the viewer out;
3. the report release rules allow it (KPI-02, KPI-04, KPI-05: the
   department head always, the division every 6 months and the directorate
   yearly, only after the department head's release; nobody can force it).

A dataset the viewer may not see answers `404` on every door, and in
lists it is left out without a count (an empty panel would tell that data
exists). Every BI read command is classified like the RCH-02 person views:
`every_bi_read_command_declares_its_datasets` fails for one that does not.

The BI platform (dataset registry and gate, #370) is built by the BI
bundle on top of `may_view`. Storage facts its thread found, which this
rule relies on: pg_ducklake 1.0.2 does not enforce table `SELECT` grants
on DuckLake tables, so the per-class gold layer is plain PostgreSQL with
one role per class; the pipeline login needs `pg_read_server_files` and
`pg_write_server_files`, which makes it admin-equivalent on the warehouse
server, so nothing of the platform lives on that server (Superset, which
had its metadata there, was replaced by native dashboards on 2026-12-16).

## 5. Clearance keys (Q-DAC-1)

**[E]** Owner, 2026-12-13 17:39 UTC (decision card): a role key per class
plus a per-service narrowing.

* Permission keys `data_access.read.v2` and `data_access.read.v3`, held
  through the normal roles on the service's owning unit (the key holds
  for the unit and every unit below; roles narrow and never widen; rule 1:
  nobody grants what they do not hold). V1 needs no key. A higher key
  implies the lower class; the zone caps it (`data_access.read.v3` counts
  as V2 in zone N). Built: `ulb_core::zone::data_access::clearance_of`.
* Each service can additionally **narrow** who of the key holders reads
  its data (a list of units or persons); the list can only restrict,
  never widen (#371).

# Slices

| Slice | Content | After |
|---|---|---|
| DAC-S1 | Core rules `ulb_core::zone::data_access` (dataset class, may_transfer, clearance, suspension state), permission keys, property tests | - |
| DAC-S2 | Catalog: `governs: data` on the confidentiality field type; `software_catalog::data_class::data_class(service)`, change listeners (built, #368) | PR 363 |
| DAC-S3 | Connections: table, commands, four-eyes clearance, link and suspension, connection declared by every outbox handler, webhook and job, check at transfer | S1, S2 |
| DAC-S4 | BI datasets: registration with source services, display gate, classification test of BI read commands | S1, S2, metrics-reports bundle |
| DAC-S5 | Per-service narrowing of clearance (Q-DAC-1) | S1, S2 |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| D1 | A new integration sends data without a check | every outbox handler declares its connection (required field); check at every delivery; a new kind starts at V1 | `every_handler_declares_its_connection_and_the_known_kinds_are_listed`, `a_new_connection_kind_is_closed_until_cleared`, `an_entry_above_the_clearance_is_held_and_sent_once_cleared`, `every_job_declares_its_flow_and_external_ones_ask_first`, `a_job_reads_only_while_its_connection_is_cleared`, `a_webhook_is_not_taken_while_its_connection_is_not_cleared`, `every_declared_connection_kind_is_listed_and_clearable`, `the_mcp_door_answers_only_up_to_its_clearance`, `every_command_about_one_service_names_the_service_for_the_mcp_door` |
| D2 | Class raised after linking, data still flows | check at every transfer; link suspended | `a_raised_class_or_a_lowered_clearance_never_widens_a_transfer` (core), `a_raised_class_suspends_every_link_above_it_on_every_door`, `a_lowered_clearance_suspends_and_an_applied_raise_resumes`, `held_for_is_decided_live_never_from_the_stored_state` |
| D3 | Someone clears a connection for V3 alone | key at root and four eyes; V3 only in zone V3 | `raising_a_clearance_needs_a_second_person_and_an_admitted_class`, `v4_never_moves_and_v3_never_moves_in_zone_n` (core), `clearing_a_connection_needs_a_second_person`, `only_key_holders_at_the_root_see_and_clear_connections`, `v3_is_never_linked_in_zone_n_whatever_a_row_says` |
| D4 | A dataset with a hidden source shows its numbers | dataset class is the maximum over all sources; clearance on every source's unit | `a_dataset_is_never_shown_below_a_source_class` (core, property) |
| D5 | A dataset without sources escapes the rule | registration refuses it | `a_dataset_has_the_class_of_its_highest_source_and_needs_one` (core) |
| D6 | Panel existence leaks data | hidden datasets are left out without a count, `404` alone | Open, #370 |
| D7 | Someone grants themselves a clearance | rule 1 of the role model | `a_clearance_never_exceeds_the_zone_and_more_grants_never_lower_it` (core), `nobody_assigns_more_than_they_hold` (roles) |
| D8 | REST, MCP and the UI differ | one command, every test runs both doors | `tests/data_connections.rs`, `tests/data_connection_links.rs`, `e2e/tests/connections.spec.ts` |
| D9 | The division sees a team's metrics before the release | KPI-05 gate after the clearance gate | Open, #370 |
