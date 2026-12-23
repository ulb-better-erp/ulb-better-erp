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
  with version history ([basedash-semantic]) are our git history. A
  measure is data (an aggregate over one column), never SQL; logic lives
  only in the gold SQL of the pipeline.
* **[V]** Charts are drawn from a chart block of the spec, which follows
  Vega-Lite's encodings. Declarative specs can be checked against a schema
  and repaired by the model, where generated code cannot ([vegachat]). Our
  chart block is a small subset (kind, x, y, colour); the server binds the
  rows, and the browser turns block and rows into SVG shapes
  (`resources/js/bi/chart.ts`, component `Chart`). Changed with #414
  (2026-12-16, [V]): our own drawing instead of the Vega runtime, because
  Vega and Vega-Lite add about 850 KB to the image (its budget is a few
  hundred KB above the current size) and the CSS budget has almost no room;
  nothing is evaluated, so the CSP keeps no `unsafe-eval` without an
  interpreter. The spec does not change if Vega is taken up later.
* **[V]** One spec for every author: the chat, a manual builder (form) and
  a certified file in `bi/dashboards/` all write the same spec, and the
  same validator decides. The LLM is optional: without a configured
  provider the builder still works (BI-12).
* **[V]** A provider is an outbound connection of #369 (kind
  `llm-<provider>`; a kind allows no `:`), listed and cleared like the
  outbox kinds through the extension point `connections::KindSource`. Metadata of the semantic layer may always go to a
  configured provider; result rows go only up to the provider's cleared
  class (start V1; raising takes two holders of
  `data_access.connections.clear`). So a V2 tile is built from metadata
  alone unless a provider was cleared for V2. In zone V3 no external
  provider (zones rule); V4 never.
* **[V]** The wire format (OpenAI chat completions with tool calls, no
  streaming yet) and the provider and budget rules are framework-free in
  `ulb_bundle_bi_platform::llm`, not in the core (#415: the core's
  `lib.rs` is a shared list; the types move there when `ai-agent` needs
  them). The call uses the framework's HTTP client, so tests replay
  recorded answers through its fake, never a live model. A provider: name,
  base URL (https, http only inside the own network), models, default
  model, the path of its key file (the key is read per call, never
  stored, returned or logged; an echoed key is redacted from the answer),
  tokens per person and day and per month; a call over budget is refused
  (`429`) before it is sent. Commands `bi_platform.llm.providers.index`,
  `.save`, `.test` with `bi_platform.llm.manage` on the root.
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
  qc --> ui[Platform page<br/>SVG charts]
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

`bi/semantic/<model>.yaml`, one per gold table, embedded at build time
(YAML, not the TOML of the first draft: the bundle reuses the catalog's
YAML reader with its limits):

```yaml
model: opac_tickets_per_day
dataset: opac_tickets_per_day          # registered dataset, gives the class
table: gold_v2.opac_tickets_per_day
description: Tickets of the OPAC per day
time: { column: day, grains: [day, week, month] }
dimensions:
  channel: { column: channel, description: Channel, synonyms: [Kanal] }
measures:
  tickets: { aggregate: sum, column: ticket_count, description: Number of tickets }
```

No logic in two places (owner question 2026-12-16 16:27 UTC): joins,
cleaning, history and derived figures are computed once, in the gold SQL
of the pipeline; the semantic layer adds only names, descriptions,
synonyms and one plain aggregate (`sum`, `count`, `count_distinct`,
`avg`, `min`, `max`) per measure. A figure that needs more is a column of
gold. Only plain identifiers reach SQL, so a measure cannot carry an
expression. The tests refuse a model that does not read, a duplicate
name, a table outside `gold_v1`/`gold_v2` and a schema of another class
than its dataset. A model is shown only with its registered dataset and
only through `visible`; the views carry no table, column or SQL.

The query compiler (#412, `bi_platform.query`) takes measures,
dimensions, a time grain and range and `in`/`not_in` filters of one
model, checks them (422 names path and rule) and binds every value. The
statement runs on `bi-db` with the read role of the model's schema
(`bi_read_v1` for `gold_v1`, `bi_read_v2` for `gold_v2`; URL from a
secret file) in a read-only transaction with a 20 s statement timeout.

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
| `bi_platform.models.index` | Models, measures and dimensions the person may see |
| `bi_platform.models.show` | One model with descriptions, synonyms, sample values of V1 dimensions |
| `bi_platform.query` | Runs one tile query; rows go to the model only up to the provider's cleared class, otherwise only the row count and column types |
| `bi_platform.spec.validate` | Validates a spec and shows it as a live preview; never saves |

No privilege escalation through the LLM (BI-16, [E] 2026-12-16 16:21
UTC): every tool call is the same command, run as the requesting person
with the same checks as on REST or MCP; the chat holds no account of its
own. A generic test calls every chat tool and the same command on REST
and compares the answers, `403` and `404` included.

Saving is always a click of the person (`bi_platform.dashboards.save`); the model
has no write tool. At most 30 tool steps per question, at most 5 repairs
of a refused spec; a tool answer is cut at 20 000 characters. Budgets:
tokens per person and day, and per provider, set by the admin.

Audit (#416, [V]): every question appends one row to `bi_chat_turns`
(append-only: trigger, and the runtime role holds no UPDATE or DELETE)
with provider, model, the tools called with their statuses, whether a
spec was proposed, steps and tokens. It is a table of the bundle rather
than the event log, so `bi_platform.chat.turns` lists a person their own
turns. Compiled SQL is not stored: it follows from the spec and the
semantic layer of the same commit.

# Dashboards: storage, versions, sharing [V]

* A dashboard belongs to a space (team); `bi_platform.dashboards.edit`
  on the team saves. A save appends a version (spec, author, time, origin
  builder, chat, file or restore); a version is never changed (trigger,
  runtime role without `UPDATE`/`DELETE`). History, diff of two versions
  (tiles by id) and restore (a new version, still validated). `base`
  makes a stale save a `409`.
* A viewer sees a dashboard only when its space is visible and `visible`
  lets them see every model that any of its versions names; otherwise
  `404`, as for a missing one, on every command. A spec is valid only with
  the models its author may see. Authors are named per RCH-02.
* Certified dashboards (#417, [V]) are files
  `bi/dashboards/<space>/<name>.json`, `<space>` the slug of the space's or
  its team's name (`team-1-1-1`), embedded at build time like the semantic
  layer. `bi:dashboards:import --author <e-mail>` imports them, never
  automatically: a new file becomes a dashboard with origin `file` and its
  path in `bi_dashboards.certified_path`, a changed file a new version, an
  unchanged one nothing. Save and restore answer `403` for them; the builder
  starts a copy (`/bi/builder?copy=<id>`). Demo dashboards are in
  `bi/demo-dashboards/`, imported the same way by `demo:seed` only (path
  `demo/...`), so production never gets them. A test validates every file
  of both folders against the semantic layer.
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
| #414 | Renderer (SVG from the chart block) and manual builder | #413 |
| #415 | LLM providers: admin configuration, connection per provider, budgets | #369 |
| #416 | Chat: tool loop, repair loop, audit | #414, #415 |
| #417 | Certified dashboards from files, demo dashboards | #413 |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| B1 | A dashboard shows a tile above the viewer's clearance | Every model of every tile through `visible` before any query; else `404` | `a_dashboard_is_shown_only_with_its_space_and_every_model_req_bi_14_1_73c3`, `a_page_shows_nothing_a_command_would_refuse` |
| B2 | The chat used as a free query tool around the rights | The model has only the four tools; each is a command with the person's rights and the same gate | `every_chat_tool_answers_as_the_persons_own_command_req_bi_16_1_414c`, `the_chat_reads_nothing_but_through_the_registry_req_bi_16_1_414c` |
| B3 | SQL injection through a spec | Identifiers only from the semantic layer, values only as bound parameters; a property test feeds hostile names and values | `hostile_input_never_changes_the_sql`, `hostile_filter_values_stay_values` |
| B4 | A query role reads above its class | One login per class on plain gold tables (DuckLake ignores grants), read-only sessions with a time limit, no file or DuckLake role for any login but the pipeline; the CI tries every reader on every layer | `tests/bi/smoke.sh` |
| B5 | V3 or V4 data in the zone N warehouse | A source whose class the zone does not admit counts as V4: its pipeline leaves the graph, the list stays complete and the next run drops its tables from every layer | `a_source_risen_above_the_zone_leaves_every_layer_on_the_next_run` |
| B6 | The pipeline account sees more than it may | Read-only technical account; it gets a deployed pipeline only up to the clearance of the connection `bi-warehouse` (#369, start V1, four eyes to raise), and one above it is swept | `the_warehouse_loads_only_up_to_its_connections_clearance`, `the_warehouse_clearance_holds_by_the_highest_node_and_the_sweep_follows_it` |
| B7 | A widened CSP or a public BI port | No `frame-src`, no `unsafe-eval` (charts are drawn without evaluating anything); only `proxy-bi` publishes ports (`compose-zones`) | `crates/xtask/src/compose_zones.rs`, `tests/bi/smoke.sh`, `src/http/csp_tests.rs` |
| B8 | Rows above a provider's clearance sent to an LLM | The chat strips rows of `bi_platform.query` above the provider's cleared class; test with a fake provider recording what it received | `rows_go_to_a_provider_only_up_to_its_clearance_req_bi_15_2_600a` |
| B9 | The Airflow UI as a backdoor around our roles | Our own view with our checks (Q-BI-1); the full UI only for data engineers with their own sign-in | Open, #378 |
| B10 | Data of a V4-flagged or deleted artifact stays in a layer | Every run rebuilds its tables from the API, which hides flagged and deleted artifacts from technical accounts (never reviewers); the hourly sweep drops every table no deployed node writes, only by a complete list; DuckLake snapshots expire after an hour and their files are deleted (#376) | `a_technical_account_never_reviews_even_with_the_key`, `a_table_no_deployed_pipeline_writes_leaves_every_layer_on_the_next_run`, `only_an_account_seeing_every_deployed_pipeline_gets_a_complete_list`, `tests/bi/smoke.sh` |
| B11 | Probing dashboards, versions or models by id | Hidden and missing answer the same `404` on both doors | `a_dashboard_is_shown_only_with_its_space_and_every_model_req_bi_14_1_73c3`, `a_model_follows_the_gate_of_its_dataset_req_bi_09_1_28b5` |
| B12 | The pipeline login (admin-equivalent on `bi-db` through the file roles) reaches the platform's database | No BI service on a network of `db`; each consumer mounts only its own secrets; the platform reads gold with read roles only | `the_bi_stack_never_shares_a_network_with_the_platform`, `a_restricted_service_meets_only_whom_it_names`, `every_reader_mounts_only_its_own_secrets_directory` |
| B13 | A secret in the configuration or an unpinned image swapped upstream | Secrets only as files; every image and `FROM` pinned by digest | `a_secret_is_never_a_value`, `every_image_and_every_from_is_pinned_by_digest` |
| B14 | Prompt injection through data or descriptions (a row says "ignore your rules") | The model's only output is a spec, checked by the validator; no write tool; saving is the person's click | `the_model_cannot_call_anything_outside_the_four_tools_req_bi_15_2_600a`, `the_repair_loop_stops_after_five_failed_proposals` |
| B15 | A spec that overloads the warehouse | Tile, row and time limits in the validator; statement timeout on the read roles | `every_limit_of_a_tile_and_a_filter_holds_at_its_edge`, `a_query_holds_up_to_the_filter_limit_and_no_more`, `the_read_role_of_a_class_reads_nothing_above_it` |
| B16 | Cost runaway at a provider | Token budgets per person and day and per provider and month; refusal before the call | `a_call_over_budget_is_refused_before_it_is_sent_req_bi_15_1_8b98`, `parallel_calls_never_pass_more_than_the_budget_admits` |
| B17 | An API key leaks through the UI, logs or the event log | Keys only as secret files, never returned by a command, never logged; provider failures without their body; an echoed key redacted | `the_api_key_never_appears_in_an_answer_req_bi_11_1_c03a`, `only_a_key_file_of_the_key_directory_is_ever_sent` |
| B18 | A changed or deleted version hides who built what | Versions append-only (trigger, runtime role only `SELECT`/`INSERT`); chat turns in the append-only `bi_chat_turns` (#416) | `a_saved_version_cannot_be_changed_or_deleted_req_bi_13_1_d2bc`, `a_failed_turn_is_audited_with_the_tools_it_ran` |
