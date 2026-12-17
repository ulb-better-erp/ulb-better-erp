---
type: Architecture
title: Bundle bi-platform
description: BI platform (#373) - native dashboards built by chat on a semantic layer over the gold layer, pg_ducklake medallion split per data class, Airflow pipelines from pipeline files; slices and abuse checks.
tags: [architecture, bundle, bi, llm, semantic-layer, dashboards, airflow, ducklake, medallion, data-access]
status: draft
generated: { by: claude-code/opus-5.5, at: "2026-12-16T17:00:00Z" }
sources:
  - id: req
    resource: /requirements/bi-platform.md
    title: Requirements BI-01..15 (owner, 2026-12-13 and 2026-12-16)
  - id: dac
    resource: /architecture/data-access.md
    title: Data access by confidentiality class (#366, DAC rules)
  - id: basedash-chat
    resource: https://www.basedash.com/docs/features/chat
    title: Basedash, chat (read 2026-12-16)
  - id: basedash-semantic
    resource: https://basedash.com/blog/introducing-basedash-semantic-layer
    title: Basedash, semantic layer and definitions (read 2026-12-16)
  - id: metabot
    resource: https://www.metabase.com/blog/ai-for-everyone-with-confidence
    title: Metabase, Metabot with own model, token limits, audit (read 2026-12-16)
  - id: rill-ai
    resource: https://docs.rilldata.com/guide/ai
    title: Rill, AI chat on metrics views, MCP, agent skills (read 2026-12-16)
  - id: lightdash
    resource: https://lightdash.com/agentic-bi
    title: Lightdash, agentic BI on a semantic layer, dashboards as code (read 2026-12-16)
  - id: cube
    resource: https://cube.dev/articles/best-semantic-layer-for-ai-and-bi-2026
    title: Cube, semantic layers for AI and BI 2026 (vendor article, read 2026-12-16)
  - id: vegachat
    resource: https://arxiv.org/abs/2601.15385
    title: "VegaChat: LLM-based chart generation with Vega-Lite, schema validation and repair loop (2026)"
  - id: airflow-auth
    resource: https://airflow.apache.org/docs/apache-airflow/3.4.0/core-concepts/auth-manager/index.html
    title: Apache Airflow 3.4, auth manager (read 2026-12-13)
  - id: ducklake
    resource: https://pgducklake.select/blog/releasing-v1/
    title: pg_ducklake 1.0 release notes (read 2026-12-13)
---

# Scope

Bundle 32 of [bundles](/architecture/bundles.md), requirements BI-02..15
([req]). Parent issue #373. Depends on `software-catalog` (data class of a
service, #368) and on the core rules of [data access][dac] (#367).
Code: crate `crates/bundles/bi-platform` (semantic model, query
compiler, dashboard spec and its validator, class rules; framework-free),
glue `src/bundles/bi_platform/`, pipeline files in `bi/pipelines/` (format in
the crate `ulb-pipeline`), the one DAG factory, semantic models and
certified dashboards in `bi/`.

Since 2026-12-16 the platform draws its own dashboards; Superset is gone
(BI-01 replaced by BI-07, owner). The warehouse and Airflow stay.

# Decisions

* **[E]** pg_ducklake holds the data in medallion layers, Airflow
  processes it and its UI is integrated (BI-02..05).
* **[E]** What a viewer sees is decided by the data class of the source
  services (BI-06, [dac]).
* **[E]** Dashboards are native in the platform, built by ourselves, and a
  person can build them by chat on the gold layer, as Basedash does
  ([basedash-chat]); Superset is not used (BI-07, BI-08, owner 2026-12-16
  15:57 UTC).
* **[E]** The admin configures LLM providers and models centrally; several
  are possible; every provider is an OpenAI-compatible endpoint (BI-11,
  owner 2026-12-16 15:59 UTC).
* **[V]** One rule, one place: visibility is `ulb_core::zone::data_access::may_view`
  plus the KPI-04/05 release, called only through the bundle helper
  `bi_platform::visible` (so the per-service narrowing of #371 slots in
  once). The bundle owns the dataset registry (#370, taken over from
  metrics-reports by agreement with the data-access thread).
* **[V]** The LLM never writes SQL and never sees a table the person may
  not see. It writes a *dashboard spec* (JSON, below) that names only
  measures and dimensions of the semantic layer; our server validates it
  and compiles it to SQL. Basedash lets its model write SQL
  ([basedash-chat]); Rill, Lightdash and Cube put a semantic layer between
  model and data ([rill-ai], [lightdash], [cube]), which makes the rights
  check one place and the result deterministic. We follow the second way.
* **[V]** The semantic layer is code: one file per gold table in
  `bi/semantic/`, reviewed in pull requests, like Rill's metrics views and
  Lightdash's models ([rill-ai], [lightdash]); Basedash's "definitions"
  with version history ([basedash-semantic]) are our git history. Data
  engineers write the SQL expression of a measure; the LLM only picks it.
* **[V]** Charts are drawn by Vega-Lite from a chart block of the spec.
  Declarative specs can be checked against a schema and repaired by the
  model, where generated code cannot ([vegachat]). Our chart block is a
  small subset (kind, x, y, colour, facet); the server turns it into the
  Vega-Lite spec and binds the data, so no LLM-written data or expression
  reaches the browser. Vega runs with its CSP-safe interpreter
  (`vega-interpreter`), so the CSP keeps no `unsafe-eval`.
* **[V]** One spec for every author: the chat, a manual builder (form) and
  a certified file in `bi/dashboards/` all write the same spec, and the
  same validator decides. The LLM is optional: without a configured
  provider the builder still works (BI-12).
* **[V]** A provider is an outbound connection of #369 (kind
  `llm:<provider>`). Metadata of the semantic layer may always go to a
  configured provider; result rows go only up to the provider's cleared
  class (start V1; raising takes two holders of
  `data_access.connections.clear`). So a V2 tile is built from metadata
  alone unless a provider was cleared for V2. In zone V3 no external
  provider (zones rule); V4 never.
* **[V]** The LLM client is one core trait (`ulb_core::llm`, OpenAI chat
  completions with tool calls) with an in-memory fake; tests and e2e use
  recorded answers, never a live model. The `ai-agent` bundle reuses it.
* **[V]** The platform reads gold through one read role per class
  (`bi_read_v1`, `bi_read_v2`) over an internal network that only `bi-db`
  and the platform's `app` share; the pipeline login never serves the
  platform.
* **[V]** Gold is split per class: schema `gold_v1`, `gold_v2`, each read
  by its own Postgres role; a higher role implies the lower ones. A query
  of a V1 tile runs with `bi_read_v1`, so even a compiler mistake cannot
  read above the tile's class.
* **[D]** Bronze and silver are DuckLake tables, read and written by the
  pipeline login only; gold tables are plain Postgres tables. Found
  2026-12-13 and reproduced: pg_ducklake 1.0.2 does not check table-level
  `SELECT` grants on DuckLake tables (its `docs/access_control.md`), and
  readers on local storage would need `pg_read_server_files`. Rights hold
  only on plain tables.
* **[D]** The pipeline login, holding the file roles DuckLake needs, counts
  as administrator of the warehouse server, so nothing of the platform
  lives on that server ([Docker](/ops/docker.md), #375).
* **[V]** Zone N holds V1 and V2 only. V3 data never leaves zone V3
  ([zones](/architecture/zones.md)); a V3 BI stack is a separate deployment
  later. V4 is never loaded; a V4 flag purges the artifact's rows.
* **[V]** Bronze loads only through our REST API with a technical,
  read-only account (`AccountKind::technical`), cleared by the four-eyes
  connection of #369; never from the platform database. So every class and
  V4 rule of the API applies to the warehouse too.
* **[V]** pg_ducklake 1.0 (June 2026, one vendor, [ducklake]) is the
  engine, but every SQL file also runs on plain Postgres 18 in CI, so the
  engine can be swapped without touching pipelines.
* **[V]** Airflow and the warehouse are compose services from official
  images pinned by digest; our image stays FROM scratch.
* **[E]** Airflow UI (Q-BI-1, #378): our own view through its REST API with
  our roles, plus a link to the full Airflow UI for data engineers; no
  iframe (owner, 2026-12-13 18:29 UTC: "Eigene Ansicht plus Link").

# Data flow

```mermaid
graph LR
  api[Platform REST API<br/>technical account] --> bronze
  bronze[bronze<br/>raw JSON] --> silver[silver<br/>conformed, class column]
  silver --> g1[gold_v1]
  silver --> g2[gold_v2]
  silver -. DuckLake tables .- bronze
  af[Airflow<br/>DAGs from pipeline files] -.runs.-> bronze
  af -.runs.-> silver
  sem[bi/semantic<br/>measures, dimensions] --> qc
  chat[Chat with LLM<br/>OpenAI-compatible] -- spec --> val[Spec validator]
  builder[Manual builder] -- spec --> val
  val --> qc[Query compiler<br/>gate per tile]
  qc -- bi_read_vN --> g1
  qc -- bi_read_vN --> g2
  qc --> ui[Platform page<br/>Vega-Lite]
```

# Pipelines instead of a manifest [V]

The planned `bi/manifest.toml` is replaced by the pipeline files of
[BI pipelines](/architecture/bi-pipelines.md): one Python file per
pipeline in `bi/pipelines/`, read statically by the crate `ulb-pipeline`.
It computes the class of every node from its sources (`dataset_class`)
and the gold schema from the class (`ulb_pipeline::gold_tables`), refuses
a gold table in the schema of another class and a node without sources,
and gives one JSON spec per pipeline that the one DAG factory reads. A
semantic model names a gold table from `gold_tables`.

# Semantic layer [V]

`bi/semantic/<model>.toml`, one per gold table:

```toml
model = "tickets_per_service"
table = "gold_v1.tickets_per_service"   # class computed from the pipeline, not here
description = "Tickets per service and day"
time = { column = "day", grains = ["day", "week", "month"] }

[dimensions.service]
column = "service_ref"
description = "Service of the catalog"

[measures.tickets]
sql = "sum(ticket_count)"               # written by a data engineer, reviewed
description = "Number of tickets"
synonyms = ["Anzahl Tickets", "Tickets"]
```

The CI (`cargo xtask bi-semantic`) refuses a model without a pipeline gold
table, a measure whose SQL is not a single aggregate over the table's own
columns, a column the table does not have, and a duplicate name. The class
of a model is the class of its table; the LLM's catalog of models is
filtered through `visible` per person.

# Dashboard spec [V]

A dashboard is one JSON document, checked by a JSON Schema in the crate
(published at `/api/bi/spec-schema` for agents) and by rules the schema
cannot say. Version 1:

```json
{
  "spec": "ulb-dashboard/1",
  "title": "Tickets by service",
  "filters": [{ "dimension": "tickets_per_service.service", "default": null }],
  "tiles": [{
    "id": "t1",
    "title": "Tickets per week",
    "query": {
      "model": "tickets_per_service",
      "measures": ["tickets"],
      "dimensions": ["service"],
      "time": { "grain": "week", "range": "last_90_days" },
      "where": [{ "dimension": "service", "op": "in", "values": ["svc-12"] }],
      "limit": 500
    },
    "chart": { "kind": "line", "x": "time", "y": "tickets", "color": "service" }
  }]
}
```

* Names are names of the semantic layer; values in `where` become bound
  parameters. Nothing in a spec is SQL.
* Limits: at most 24 tiles, 5000 rows per tile, 20 s statement timeout.
* Chart kinds: `kpi`, `line`, `area`, `bar`, `stacked_bar`, `scatter`,
  `pie`, `table`, `heatmap`; the validator checks that the encodings fit
  the kind (a `line` needs a time or ordered x).
* Repair loop: a spec that fails goes back to the model with the
  validator's messages, at most 5 rounds ([vegachat]); then the chat shows
  the errors and the builder opens on the last spec.

# Chat [V]

The chat is a tool-calling loop against the configured provider. Tools,
each a command of the bundle with the person's rights:

| Tool | What it does |
|---|---|
| `bi.models` | Models, measures and dimensions the person may see |
| `bi.describe` | One model with descriptions, synonyms, sample values of V1 dimensions |
| `bi.query` | Runs one tile query; rows go to the model only up to the provider's cleared class, otherwise only the row count and column types |
| `bi.propose` | Validates a spec and shows it as a live preview; never saves |

Saving is always a click of the person (`bi.dashboards.save`); the model
has no write tool. At most 30 tool steps per question. Every turn, tool
call, compiled SQL, provider and token count goes to the event log.
Budgets: tokens per person and day, and per provider, set by the admin.

# Dashboards: storage, versions, sharing [V]

* A dashboard belongs to a space (team); a save appends a version (spec,
  author, time, origin chat or builder); a version is never changed.
  History, diff of two versions and restore (a new version).
* A viewer sees a dashboard only when `visible` lets them see every model
  of every tile; otherwise `404`, as for a missing one. The same holds
  for every old version.
* Certified dashboards are files in `bi/dashboards/`, imported by a CLI
  command, read-only in the UI (copy to edit). Every bundle's demo set
  brings its demo dashboards there.
* Every command is served on REST and MCP, so an external agent (MCP)
  builds dashboards through the same validator.

# Slices

| Issue | Slice | After |
|---|---|---|
| #374 | Declare the glue module | - |
| #375 | Warehouse and Airflow as compose services; `cargo xtask bi-compose` | #374 |
| #377 | Superset removed from the stack, this design | #375 |
| #376 | Medallion layers, DAG factory, deploy (owned by [BI pipelines](/architecture/bi-pipelines.md)) | #375, #367 |
| #370 | Dataset registry and the data-class gate | #374, #367 |
| #378 | Airflow processing view (owned by [BI pipelines](/architecture/bi-pipelines.md)) | #376 |
| #411 | Semantic layer files and `cargo xtask bi-semantic` | #376 |
| #412 | Query compiler, read roles per class, `bi.query` | #411, #370 |
| #413 | Dashboard spec, validator, storage with versions and sharing | #412 |
| #414 | Renderer (Vega-Lite) and manual builder | #413 |
| #415 | LLM providers: admin configuration, connection per provider, budgets | #369 |
| #416 | Chat: tool loop, repair loop, audit | #414, #415 |
| #417 | Certified dashboards from files, demo dashboards | #413 |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| B1 | A dashboard shows a tile above the viewer's clearance | Every model of every tile through `visible` before any query; else `404` | Open, #413 |
| B2 | The chat used as a free query tool around the rights | The model has only the four tools; each is a command with the person's rights and the same gate | Open, #416 |
| B3 | SQL injection through a spec | Identifiers only from the semantic layer, values only as bound parameters; a property test feeds hostile names and values | Open, #412 |
| B4 | A query role reads above its class | One login per class on plain gold tables (DuckLake ignores grants), read-only sessions with a time limit, no file or DuckLake role for any login but the pipeline; the CI tries every reader on every layer | `tests/bi/smoke.sh` |
| B5 | V3 or V4 data in the zone N warehouse | Loader refuses a source whose class the zone does not admit; V4 never | Open, #376 |
| B6 | The pipeline account sees more than it may | Read-only technical account, cleared by four eyes (#369) | Open, #376 |
| B7 | A widened CSP or a public BI port | No `frame-src`, no `unsafe-eval` (Vega's interpreter); only `proxy-bi` publishes ports (`compose-zones`) | `crates/xtask/src/compose_zones.rs`, `tests/bi/smoke.sh` |
| B8 | Rows above a provider's clearance sent to an LLM | `bi.query` strips rows above the provider's cleared class; test with a fake provider recording what it received | Open, #416 |
| B9 | The Airflow UI as a backdoor around our roles | Our own view with our checks (Q-BI-1); the full UI only for data engineers with their own sign-in | Open, #378 |
| B10 | Data of a V4-flagged or deleted artifact stays in a layer | Purge on `v4.flagged` and deletion in every layer | Open, #376 |
| B11 | Probing dashboards, versions or models by id | Hidden and missing answer the same `404` on both doors | Open, #370 |
| B12 | The pipeline login (admin-equivalent on `bi-db` through the file roles) reaches the platform's database | No BI service on a network of `db`; each consumer mounts only its own secrets; the platform reads gold with read roles only | `the_bi_stack_never_shares_a_network_with_the_platform`, `a_restricted_service_meets_only_whom_it_names`, `every_reader_mounts_only_its_own_secrets_directory` |
| B13 | A secret in the configuration or an unpinned image swapped upstream | Secrets only as files; every image and `FROM` pinned by digest | `a_secret_is_never_a_value`, `every_image_and_every_from_is_pinned_by_digest` |
| B14 | Prompt injection through data or descriptions (a row says "ignore your rules") | The model's only output is a spec, checked by the validator; no write tool; saving is the person's click | Open, #416 |
| B15 | A spec that overloads the warehouse | Tile, row and time limits in the validator; statement timeout on the read roles | Open, #413 |
| B16 | Cost runaway at a provider | Token budgets per person, day and provider; refusal before the call | Open, #415 |
| B17 | An API key leaks through the UI, logs or the event log | Keys only as secret files, never returned by a command, never logged | Open, #415 |
| B18 | A changed or deleted version hides who built what | Versions append-only; chat turns and saves in the event log | Open, #413 |
