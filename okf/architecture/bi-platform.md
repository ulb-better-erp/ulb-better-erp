---
type: Architecture
title: Bundle bi-platform
description: BI platform (#373) - Superset embedded with guest tokens, pg_ducklake warehouse with medallion layers split per data class, Airflow pipelines from a manifest; slices and planned abuse checks.
tags: [architecture, bundle, bi, superset, airflow, ducklake, medallion, data-access]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-13T18:00:00Z }
sources:
  - id: req
    resource: /requirements/bi-platform.md
    title: Requirements BI-01..06 (owner, 2026-12-13 17:40 UTC)
  - id: dac
    resource: /architecture/data-access.md
    title: Data access by confidentiality class (#366, DAC rules)
  - id: superset-embed
    resource: https://superset.apache.org/user-docs/using-superset/embedding
    title: Apache Superset, embedding dashboards (read 2026-12-13)
  - id: airflow-auth
    resource: https://airflow.apache.org/docs/apache-airflow/3.4.0/core-concepts/auth-manager/index.html
    title: Apache Airflow 3.4, auth manager (read 2026-12-13)
  - id: ducklake
    resource: https://pgducklake.select/blog/releasing-v1/
    title: pg_ducklake 1.0 release notes (read 2026-12-13)
---

# Scope

Bundle 32 of [bundles](/architecture/bundles.md), requirements BI-01..06
([req]). Parent issue #373. Depends on `software-catalog` (data class of a
service, #368) and on the core rules of [data access][dac] (#367).
Code: crate `crates/bundles/bi-platform` (manifest, class rules, guest
token claims; framework-free), glue `src/bundles/bi_platform/`, pipeline
files in `bi/` (manifest, SQL, the one DAG factory, Superset exports).

# Decisions

* **[E]** Superset shows the data, pg_ducklake holds it in medallion
  layers, Airflow processes it and its UI is integrated (BI-01..05).
* **[E]** What a viewer sees is decided by the data class of the source
  services (BI-06, [dac]).
* **[V]** One rule, one place: visibility is `ulb_core::zone::data_access::may_view`
  plus the KPI-04/05 release, called only through the bundle helper
  `bi_platform::visible` (so the per-service narrowing of #371 slots in
  once). The bundle owns the dataset registry (#370, taken over from
  metrics-reports by agreement with the data-access thread).
* **[V]** Viewers never sign in to Superset. Our server mints a guest token
  ([superset-embed]) for one dashboard after the gate; Superset keeps no
  role list of our users. Authors sign in to Superset with the same
  upstream OIDC provider; our platform is an OIDC client, not a provider.
* **[V]** Gold is split per class: schema `gold_v1`, `gold_v2`, each read
  by its own Postgres role; a higher role implies the lower ones. A
  Superset database connection uses exactly one of these roles, so even a
  Superset mistake cannot read above the connection's class.
* **[D]** Bronze and silver are DuckLake tables, read and written by the
  pipeline login only; gold tables are plain Postgres tables. Found
  2026-12-13 and reproduced: pg_ducklake 1.0.2 does not check table-level
  `SELECT` grants on DuckLake tables (its `docs/access_control.md`), and
  readers on local storage would need `pg_read_server_files`. Rights hold
  only on plain tables.
* **[D]** The pipeline login, holding the file roles DuckLake needs, counts
  as administrator of the warehouse server, so Superset's metadata runs on
  its own server and network ([Docker](/ops/docker.md), #375).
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
* **[V]** Superset, Airflow and the warehouse are compose services from
  official images pinned by digest; our image stays FROM scratch.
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
  g1 --> ss[Superset]
  g2 --> ss
  ss -- guest token after gate --> ui[Platform page]
  af[Airflow<br/>DAGs from manifest] -.runs.-> bronze
  af -.runs.-> silver
```

# Manifest [V]

`bi/manifest.toml` declares every table: layer, source services (catalog
references), the SQL file and, for gold, the dashboards that use it. The
class is computed (`dataset_class` of the sources), never written by hand;
the CI refuses a gold table in the schema of another class and a table
without sources. Airflow reads the same manifest through one DAG factory,
so no DAG carries its own logic and the SQL is tested without Airflow.

# Slices

| Issue | Slice | After |
|---|---|---|
| #374 | Declare the glue module (comment-only stub, this design pull request); crate, switch and demo set come with the first slice | - |
| #375 | Warehouse, Superset, Airflow as compose services; `cargo xtask bi-compose` | #374 |
| #376 | Medallion layers, manifest, first pipeline, demo pipeline | #375, #367 |
| #370 | Dataset registry and the data-class gate | #374, #367 |
| #377 | Superset dashboards embedded with guest tokens | #375, #370 |
| #378 | Airflow processing view | #376 |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| B1 | A guest token for a dashboard with a dataset above the viewer's clearance | Token minted only after `visible` for every dataset of the dashboard | Open, #377 |
| B2 | A guest uses Superset as a query tool (SQL Lab, explore, export) | Guest role without these permissions; checked against Superset's role export | Open, #377 |
| B3 | Injection through row-level-security clauses | Clauses built from ids by the bundle, never from text | Open, #377 |
| B4 | A Superset connection or role reads above its class | One role per class on plain gold tables (DuckLake ignores grants); an attempted read per role and table in CI | Open, #376 |
| B5 | V3 or V4 data in the zone N warehouse | Loader refuses a source whose class the zone does not admit; V4 never | Open, #376 |
| B6 | The pipeline account sees more than it may | Read-only technical account, cleared by four eyes (#369) | Open, #376 |
| B7 | A widened CSP or a public BI port | Only `frame-src` gains one origin; only `proxy-bi` publishes ports (`compose-zones`); Superset's own CSP names only the platform as frame ancestor | `crates/xtask/src/compose_zones.rs`, `tests/bi/smoke.sh` |
| B8 | A leaked guest token | At most 5 minutes, never stored, one dashboard | Open, #377 |
| B9 | The Airflow UI as a backdoor around our roles | Our own view with our checks (Q-BI-1); the full UI only for data engineers with their own sign-in | Open, #378 |
| B10 | Data of a V4-flagged or deleted artifact stays in a layer | Purge on `v4.flagged` and deletion in every layer | Open, #376 |
| B11 | Probing dashboards or pipelines by id | Hidden and missing answer the same `404` on both doors | Open, #370 |
| B12 | The pipeline login (admin-equivalent on `bi-db` through the file roles) alters Superset's guest role or reaches the platform's database | Superset's metadata on its own server and network; no BI service on a network of `db`; each consumer mounts only its own secrets | `the_bi_stack_never_shares_a_network_with_the_platform`, `a_restricted_service_meets_only_whom_it_names`, `every_reader_mounts_only_its_own_secrets_directory` |
| B13 | A secret in the configuration or an unpinned image swapped upstream | Secrets only as files; every image and `FROM` pinned by digest | `a_secret_is_never_a_value`, `every_image_and_every_from_is_pinned_by_digest` |
