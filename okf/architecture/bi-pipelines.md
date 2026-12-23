---
type: Architecture
title: BI pipelines as nodes and as Python code
description: Design of the pipeline format ulb-pipeline/1 (a restricted Python file, one function per node, parameter names as edges), the node editor, the one DAG factory in Airflow, rights, versions, slices and abuse potential.
tags: [architecture, bi, airflow, pipelines, node-editor, medallion, data-access]
status: draft
generated: { by: claude-code/opus-5.5, at: "2026-12-16T16:45:00Z" }
sources:
  - id: req
    resource: /requirements/bi-pipelines.md
    title: Requirements PIPE-01..14 (owner, 2026-12-16 16:30 UTC)
  - id: bi
    resource: bi-platform.md
    title: Bundle bi-platform (warehouse, layers, data-class gate, dashboards)
  - id: dac
    resource: data-access.md
    title: Data access by confidentiality class
  - id: hamilton
    resource: https://hamilton.apache.org/concepts/node/
    title: "Apache Hamilton, functions, nodes and dataflow: dependencies are parameter names that match other functions (read 2026-12-16)"
  - id: elyra
    resource: https://elyra.readthedocs.io/en/latest/user_guide/pipelines.html
    title: "Elyra, visual pipeline editor: .pipeline file, export to an Airflow Python DAG, export only (read 2026-12-16)"
  - id: dag-factory
    resource: https://www.astronomer.io/docs/learn/airflow-3/dag-factory
    title: Astronomer, DAG Factory for Airflow 3 (YAML to DAGs, read 2026-12-16)
---

# Scope

The owner wants developers to fill the medallion layers of the
[BI platform](bi-platform.md)[^bi] with Airflow pipelines, built in a node editor inside the
platform and also as Python in an IDE, on the same pipeline
(PIPE-01..06).[^req] This page decides how. It replaces the planned
`bi/manifest.toml` of #376: the pipelines are the manifest. Agreed with
the dashboards lane on 2026-12-16: this lane owns the format, the DAG
factory, #376 and #378; #370 and #411..#417 stay there, and the
semantic layer reads gold tables through `ulb_pipeline::gold_tables`.

# Prior art (2026-12-16)

| Tool | Source of truth | Round trip code and nodes |
|---|---|---|
| Elyra | A `.pipeline` file from a visual editor, exported to an Airflow Python DAG[^elyra] | One way: export only |
| DAG Factory | YAML files, turned into DAGs by one factory in Airflow[^dag-factory] | No editor; YAML is the code |
| Hamilton | Plain Python functions; a parameter name that matches another function is an edge[^hamilton] | The graph is derived from the code, read only |
| Kedro-Viz, Dagster UI | Python code | Views only, read only **[U]** |
| Node-RED, n8n, ComfyUI | JSON of the canvas with positions | Code only inside nodes; no file a developer writes by hand **[U]** |

Finding: the tools that make Python the source show the graph read only;
the tools that make the canvas the source export code one way. Nothing
found keeps both editable. The gap closes when the code format is so
restricted that the graph is exactly its structure and nothing else.

# Decisions

* **[V]** One pipeline is one Python file in a restricted form
  (format `ulb-pipeline/1`): a docstring, one import, one `pipeline(...)`
  call, then one decorated function per node. As in Hamilton, a
  parameter name is an edge to the node of that name.[^hamilton] Because
  the file holds nothing but nodes and edges, the node editor and the
  IDE edit the same thing (PIPE-04, PIPE-07).
* **[V]** The format lives in its own framework-free crate
  `crates/pipeline` (`ulb-pipeline`), not in the bundle crate: the
  bundle's crate (#370), `cargo xtask` and the editor's glue all read
  pipelines with it, and it needs no `BundleEntry` of its own.
* **[V]** The platform parses the file statically in Rust and never runs
  it (PIPE-08). Anything outside the form is refused with line and reason,
  so nothing is silently dropped when the editor writes the file back.
* **[V]** The platform writes one canonical form: fixed order of keyword
  arguments, double quotes, two blank lines between blocks, and the line
  breaking a Black-style formatter (`ruff format`) produces, so an IDE's
  formatter and the editor agree. Parse then write is the identity on a
  canonical file; write then parse is the identity on every spec.
* **[V]** No stored coordinates. The canvas lays nodes out in three
  columns, bronze, silver, gold, in file order; moving a node in its
  column moves its function in the file. Layout never shows up in a diff.
* **[V]** The JSON form of a parsed file (`ulb-pipeline/1`) is what is
  stored next to the text, compared and deployed; the one DAG factory in
  `bi/dags/` reads only this JSON from our API, as DAG Factory reads YAML,[^dag-factory]
  so no DAG carries its own logic (#376).
* **[V]** Node kinds: `source` (bronze, loads one endpoint of our REST API
  with the technical account), `sql` (silver or gold, one `SELECT` whose
  inputs are named `{parameter}`), `python` (silver or gold, rows in and
  rows out, isolated runner, PIPE-11, own slice). A node reads only
  nodes of its own or a lower layer.
* **[V]** A node's name starts with its layer (`bronze_`, `silver_`,
  `gold_`); the table is the name without the prefix in the layer's
  schema; for gold the schema is `gold_v<class>`, with the class computed
  from the catalog services of all sources upstream
  (`dataset_class`, [data access](data-access.md)[^dac]), never written by hand. A table has one writing
  pipeline in the whole warehouse.
* **[V]** A parameter that names no node of the file is an input from
  another deployed pipeline (the table registry); deploy refuses it when
  no deployed pipeline writes that table.
* **[V]** SQL may name tables only through `{parameter}`; a schema name
  of the warehouse (`bronze.`, `silver.`, `gold_`) written as text is
  refused, so the edges are complete.
* **[V]** Rights: `bi_platform.pipelines.view`, `.author` (create and save
  versions; the author must be cleared for the class of every source),
  `.deploy` (a second person who wrote no version since the last
  deployed one), `.run`
  (#378), `.python` (author Python nodes). Hidden and missing pipelines
  answer the same `404`.
* **[V]** Deploy (#376, PR 829): `bi_platform.pipelines.deploy` by a
  second person with the key `.deploy`; deployments are append-only, the latest one of a pipeline is its
  deployed version. The new version must fit twice: against the deployed
  pipelines the deployer may see, with the problems about its own nodes,
  so an input from a hidden pipeline answers exactly like one nobody
  writes; then against every deployed pipeline, with one message that
  names nothing (a node another pipeline writes, also one left out, or a
  node a hidden pipeline reads). A pipeline counts as seen when the
  deployer may see every source of every version, every service upstream
  and every pipeline it reads from. Python nodes are refused until #423.
* **[V]** Four eyes on the content (#866, PR 1026): the deploy names the
  version the reviewer saw (`version` is required; versions are
  append-only, so the number pins the content). Refused (`403`) is anyone
  who created a version after the last version ever deployed up to that
  number: a colleague who saves the author's file again with a new title
  does not make it reviewed. Redeploying a version that was deployed
  before needs no new reviewer. A version imported from Git counts the
  pusher as its author; the merge in GitLab is the review there.
* **[V]** A stored version is checked by today's rules wherever it is
  deployed or run (#866): versions outlive rule changes. Deploy refuses an
  invalid one (`422`); `deployed` leaves it out, keeps its tables taken
  (P8) and answers `complete: false`, so no sweep drops its tables until
  a valid version replaces it; Airflow receives the checked spec, not the
  stored JSON. Display (show, export, diff) stays lenient, so a reviewer
  can still read an old version.
* **[V]** `bi_platform.pipelines.deployed` is what the DAG factory reads:
  version, spec and the target table of every node, gold in the schema of
  its computed class, only what the caller may see. A deployed pipeline
  that no longer fits (its service left the catalog or rose to V4) is
  left out with everything reading it; the others keep running.
* **[V]** One DAG factory (`bi/dags/ulb_factory.py`, #376) reads that
  list with a technical account's reader token and makes one DAG per
  pipeline, one task per node; `bi/dags/ulb_plan.py` (standard library
  only) writes the SQL, so tests run it without Airflow. Bronze and silver
  are DuckLake tables, gold stays a heap table (B4). A broken pipeline
  loses only its own DAG; the token follows no redirect.
* **[V]** Airflow reaches the platform through its proxy on the `bi`
  network (`ULB_API_URL`) with the Host of the platform's `APP_URL`
  (TrustHosts). The technical account's token is written by
  `bi:airflow-token` into a file only Airflow and the app see, never
  printed; a run that cannot write the file keeps the working token. The
  account needs `bi_platform.pipelines.view` and the clearance of the
  sources it should run. Rows go into bronze as `VALUES` in chunks of 500,
  because DuckDB has no `json_array_elements`.
* **[V]** Sweep of the warehouse (#376, B10, PR 988): the DAG
  `ulb_sweep` drops every hour each table, view or partitioned table in
  bronze, silver and `gold_v<n>` that no deployed node writes, one object
  per transaction (pg_ducklake has no subtransactions), then expires
  DuckLake snapshots older than an hour (`expire_older_than`, set by
  `initdb.sh`) and deletes their files, so the rows leave the disk two to
  three hours after the drop. Time travel further back is not needed:
  every run rebuilds its tables. It reads the list when it runs and drops
  only when `bi_platform.pipelines.deployed` answers `complete: true`
  (the caller holds a key and sees every deployed pipeline; one left out
  because a source rose to V4 does not count). That one bit says whether
  hidden pipelines exist, accepted. An account that does not see every
  pipeline blocks the sweep; only the failed task says so (follow-up).
  A node's table must be a plain name (`bronze_1x` is refused).
* **[V]** Warehouse clearance (#376, B6): the warehouse is the
  connection kind `bi-warehouse` (#369). A technical account gets a
  deployed pipeline only when the highest class of its nodes is cleared
  for that kind; one above it counts as seen, so `complete` stays true and
  the sweep drops its tables. The kind starts at V1 like every new kind
  (D1), so after the update two persons clear it for V2; pause the DAGs
  before. A user whose account kind is unknown is held to it too. The
  ceiling keys on the account kind: Airflow must read with the token of
  `bi:airflow-token`, which is always a technical account; a person's token
  gets the person's list (accepted).
* **[V]** A source whose class the zone does not admit (V3 in zone N)
  counts as V4: its pipeline leaves the graph and its tables are swept
  (#376, B5). The warehouse holds only zone N data; a V3 warehouse is a
  separate deployment in zone V3.
* **[V]** Source binding (#604, planned): a source's `api` must name
  exactly one `GET` command that declares `SourceOf` next to itself;
  any other path is refused. `SourceOf` says what the answer carries:
  one catalog service, taken from the command's `ServiceAnswer` and its
  path parameters (that service must be among the node's `services`), or
  a fixed class floor for rows of a classed type not tied to one service.
  The source's class is the highest of the floor, the bound service and
  the declared services: declared services can raise it, never lower it.
  The rule is checked in the app (the crate stays pure) at check, save,
  import, Git import and restore, and again when a stored version is read
  (a version that breaks it is left out like #866, the list incomplete).
  Airflow loads only the bound path. The technical account of Airflow runs
  only declared sources (second step). The class floor holds for zone N.
* **[V]** A technical account is never a V4 reviewer, even holding
  `core.v4.review`: its token feeds Airflow and zone V3, where a flagged
  artifact must vanish on the next run (#376).
* **[V]** Secrets of imports (PIPE-16, slice 1): a named value with a data
  class, stored by an author cleared for that class on REST or MCP and
  encrypted with the application key; the model holds no value, so no
  list decrypts one. Writing over MCP is allowed (the person's own client
  sends what the person typed); PIPE-16.3 means no answer, refusal or
  log carries a value, and the in-app agent is never offered a command
  that takes one (`NeverForAgent`). Values skip the input middleware's
  trimming (`secret_value`), since nobody could notice a changed value.
  Store and delete are one conditional statement each, so a concurrent
  raise of the class is never overwritten.
* **[V]** The factory runs a node's SQL as the warehouse login
  `bi_pipeline`, which holds the server's file roles because DuckLake
  needs them. So a query may call only functions of an allowlist
  (`crates/pipeline/src/calls.rs`), names no keyword that writes, no
  `pg_` catalog name, no comment inside a comment and selects no field
  from a bracket or a string (which PostgreSQL may read as a call). The
  login has a time and a temporary-file limit.
* **[U]** Open: a login without file roles as the real boundary; whether
  pg_duckdb or pg_ducklake add a function of one record argument reachable
  as `alias.f` (core PostgreSQL 16 has only harmless ones); ordering
  between DAGs of different pipelines (Airflow assets).
* **[U]** Known gap: when a pipeline's own deployed version is broken,
  its readers are already left out, so a new version that drops a node
  they read is not refused (review of PR 829, low).
* **[V]** Versions are append-only; a deploy pins one version; restore
  saves an old version as a new one (PIPE-10).
* **[V]** Import is the same command on every door: the web page (upload
  or paste), REST, MCP and the console (`bi:pipelines:import <file>`);
  export downloads the canonical file. Git sync with a GitLab repository
  follows below (PIPE-13, #424).
* **[V]** Curated pipelines are reviewed files in `bi/pipelines/` of this
  repository (the demo pipeline `opac_tickets.py` first, whose gold table
  `gold_v2.opac_tickets_per_day` the first semantic model of #411 reads);
  `cargo xtask bi-pipelines` keeps them canonical, named after their key,
  and every table written by one pipeline only.
* **[V]** A Python package `ulb_pipelines` in `bi/sdk/` gives the IDE the
  decorators for completion and type checks; a CI test imports every
  curated file with it and compares the result to the Rust parser's JSON,
  so the two readings cannot drift.
* **[V]** Storage (#421): tables `bi_pipelines` (key, title) and
  `bi_pipeline_versions` (number, canonical file, spec, source services,
  author, time), append-only by trigger and by the runtime role's rights.
  Commands `bi_platform.pipelines.index/show/export/versions` (reads) and
  `.import` (saves the next version of the key its header names). Keys
  `bi_platform.pipelines.view` and `.author` on the root; a pipeline is
  visible when the viewer's clearance reaches every source of every
  version (an old version stays readable), and saving needs the clearance
  for every source of the new file. A service missing from the catalog
  counts as V2 of the root, as for datasets.
* **[V]** History (#421, PR 843): `bi_platform.pipelines.diff` lists the
  changes between two versions field by field (header, removed nodes,
  then the newer file's nodes, matched by name; a rename is removed plus
  added); `.restore` saves an old version's file again as the next
  version, read again under today's rules, so the history stays
  append-only. Console `bi:pipelines:import <file> --as <email>` and
  `bi:pipelines:export <key> --as <email>` act with exactly that account's
  rights; a disabled account is refused, hidden and missing read alike.
  Saving a version with a Python node needs `bi_platform.pipelines.python`
  besides `.author`.
* **[V]** Warehouse layout (#376, first part): `docker/bi/initdb.sh`
  creates the schemas `bronze`, `silver`, `gold_v1`, `gold_v2`, owned by
  `postgres` so the pipeline login (usage and create on all four) cannot
  grant more; the logins `bi_read_v1` (gold_v1) and `bi_read_v2` (gold_v1
  and gold_v2) read new gold tables through default privileges, in
  read-only sessions with a 20 s limit and 10 connections; their URLs are
  in `bi-secrets` under `platform/` for #412. Finding: DuckLake has no
  `jsonb`, so bronze is `doc json`, locally too.
* **[V]** Local runner (PIPE-14, #425): `bi/sdk/local_run.py <file>
  [--fixtures <dir>]` prints one SQL script for `psql`. Each source node
  reads `<dir>/<node>.json` (a JSON array of `doc` rows) instead of the
  platform's API, each SQL node becomes `CREATE TABLE ... AS` its query.
  Locally gold is the single schema `gold`, because the class split needs
  the catalog. Python nodes are refused (they run only in the isolated
  runner of #423). The demo's fixtures live in
  `bi/pipelines/fixtures/opac_tickets/`; a Rust test runs the script and
  checks the gold rows. A file without `pipeline(...)` or without a node
  fails in the SDK before any SQL is printed.
* **[V]** The canonical form is checked against the real formatter: CI
  writes 2000 random valid pipelines (`cargo xtask bi-pipeline-samples`)
  and `ruff format --check` must leave every one unchanged. Black's rules
  that matter: a call's arguments stay on one line between the brackets
  when they fit; a list with several items never does; a single `def`
  parameter on its own line gets a trailing comma; an empty body is
  `...` on the `def` line. Python bodies are kept as written, not
  reformatted.
* **[V]** Git sync (#424, PIPE-13): one GitLab project per instance,
  `BI_PIPELINES_GITLAB_PROJECT` (its full path), on the GitLab instance,
  token and webhook token of gitlab-sync. Pipeline files are
  `pipelines/**/*.py`. Unset: the webhook ignores pushes, a proposal
  answers `409`.
  * Webhook `POST /webhooks/bi-pipelines` (connection `gitlab`, V2; wrong
    or missing token `404`) queues the job `bi_platform.git_import` for a
    push to the default branch of that project.
  * The payload is only a pointer and a filter. The job asks GitLab for
    the facts (#913): the default branch is the project's in GitLab, not
    the payload's; `after` must be the head of that branch or an ancestor
    of it
    (merge base), the push must be in the project's push events with the
    same author id, branch, `commit_from` and `commit_to` (a forged event
    with the shared webhook token imports nothing), and the changed paths
    come from GitLab's compare of `before..after` (the tree of `after` for
    a new branch). A compare GitLab cut short refuses the push. From the
    push event on, only GitLab's facts are used (author id and name,
    branch, commits); a payload field changes nothing.
  * Every byte of a GitLab request path outside the RFC 3986 unreserved
    set is percent-encoded, and the transport never sends a path that is
    not plain (#1003). A pipeline file name outside `A-Z a-z 0-9 . _ - /`
    refuses the push with a comment.
  * The pusher is the account linked to the GitLab user id (link source
    `gitlab-user`, the decimal id; a user name can be renamed and taken
    over). Every file is read at the pusher's own commit `after`, so a
    version always holds what its author pushed; it records
    `git_commit`, the pipeline `git_path`.
  * All or nothing: a missing link, a disabled account, a file the account
    may not save (author key, clearance, Python key, hidden and missing
    read alike), a broken file, one key at two paths, a path linked to
    another key, or a limit refuses the whole push; GitLab gets one
    comment on the commit that mentions the pusher and lists each problem
    as inline code (no mention, reference or markdown from file text).
  * Order and replays: per-key advisory locks in a fixed order; a file
    whose text equals the latest version adds none; `bi_pipelines.git_seen`
    holds the newest commit processed, and a push whose commit is an
    ancestor of it is stale and skipped (resent or late events never roll
    back). GitLab is never called inside the transaction; a `git_seen`
    that changed meanwhile runs the job again.
  * A Git-linked pipeline (`git_path` set) is changed only through Git:
    import and restore answer `409`; `bi_platform.pipelines.propose`
    (`POST /api/bi/pipelines/{key}/merge-requests`, `202`, the checks of an
    import, the file's key must match, 20 per account and hour) opens
    branch, commit and merge request through the outbox, idempotent by a
    marker, naming the account by name only. The platform never merges;
    the merge is a push and imports.
  * The write commands of the bundle declare themselves next to their
    command (`bi_platform::Write`) instead of one list in `mod.rs`
    (shared-files check).
* **[V]** The editor is our own SVG canvas (no library: the CSS budget has
  a few bytes left, and the canvas is small), plus a list view with every
  action of the canvas (PIPE-12), plus the code view with the text of the
  file. All three edit one draft; saving makes a version. Design:
  [node editor](bi-pipeline-editor.md).

# Format

The demo pipeline `bi/pipelines/opac_tickets.py`, as the platform writes it:

```python
"""Tickets of the OPAC per day, state and channel: the demo of the medallion layers."""

from ulb_pipelines import pipeline, source, sql

pipeline(key="opac_tickets", title="OPAC tickets per day", schedule="@daily")


@source(api="/api/tickets", services=["component:default/opac"])
def bronze_tickets():
    """Tickets from the platform's REST API, one raw JSON document per row."""


@sql(layer="silver")
def silver_tickets(bronze_tickets):
    """One row per ticket with its day, state and channel."""
    return """
        SELECT
            (doc->>'id')::bigint AS id,
            (doc->>'created_at')::date AS day,
            doc->>'state' AS state,
            doc->>'channel' AS channel
        FROM {bronze_tickets}
        """


@sql(layer="gold")
def gold_opac_tickets_per_day(silver_tickets):
    """Tickets per day, state and channel (semantic model of #411)."""
    return """
        SELECT day, state, channel, count(*) AS ticket_count
        FROM {silver_tickets}
        GROUP BY day, state, channel
        """
```

Grammar of the form (everything else is refused):

| Part | Rule |
|---|---|
| Docstring | First statement, a string; the pipeline's description |
| Import | `from ulb_pipelines import` the names used, sorted |
| Header | `pipeline(key=…, title=…, schedule=…)`: key `[a-z][a-z0-9_]{2,40}`, schedule a preset (`@hourly`, `@daily`, `@weekly`) or `None` |
| Node | Decorator `@source(…)`, `@sql(…)` or `@python(…)` with literal keyword arguments; `def <name>(<parameters>):`; optional docstring; `sql`: `return """` alone on its line, the query, `"""`; `python`: any body, kept as text; `source`: docstring only, or `...` |
| Literals | Strings (escapes `\\ \" \' \n \t` only), lists of strings, `None`; no comments outside bodies; spaces, no tabs |
| Bronze | A source node writes table `bronze.<name>` with one `doc json` column per record of the endpoint (#376; DuckLake has no `jsonb`, found 2026-12-17) |
| Comments | Inside a node's body only |

# Slices

| Issue | Slice | After |
|---|---|---|
| #420 | Format: parser, writer, validator, JSON, `gold_tables`, `cargo xtask bi-pipelines`, SDK package and its parity test | - |
| #421 | Storage, versions, rights, import and export on every door, demo set | #420, #370 |
| #422 | Node editor page: canvas, list view, code view | #421 |
| #376 | Medallion schemas and reader roles, DAG factory, deploy by a second person, demo pipeline running in Airflow | #421 |
| #378 | Processing view (runs, logs, re-run) | #376 |
| #423 | Python nodes in an isolated runner | #376 |
| #424 | Git sync with a GitLab repository | #421 |
| #425 | Local runner for the IDE | #420 |

# Abuse potential [V]

| # | Risk | Answer | Test |
|---|---|---|---|
| P1 | Code runs on the platform when a file is imported | The file is parsed, never run; no Python in our image | `the_pipeline_module_runs_nothing_and_reads_nothing` |
| P2 | An author reads data above their clearance through a pipeline | Saving checks the class of every source upstream against the author's clearance; deploy checks again for the deployer, also through other pipelines and their older versions | `saving_needs_the_clearance_for_every_source_req_pipe_09_2_7787`, `an_input_from_a_hidden_pipeline_answers_like_a_missing_one`, `an_older_version_upstream_keeps_its_readers_hidden` |
| P3 | A gold table lands in a schema below its class | Schema computed from the class, never written | `a_gold_table_is_never_below_the_class_of_a_source_upstream` |
| P4 | SQL reads a table not declared as an edge, or reaches files, settings or other SQL | Warehouse schema names in SQL text refused, also quoted or split by line breaks and comments, and `$` quoting and `U&` escapes refused; calls only of allowlisted functions, no writing keyword, no `pg_` catalog name, no nested comment, no field selected from a bracket or a string (#376). The login keeps its file roles (DuckLake needs them) | `every_way_to_name_a_schema_in_sql_is_refused`, `a_query_reaching_files_settings_or_writes_is_refused_before_saving`; the login: [V] the validator is the boundary (DuckLake allows no per-pipeline role), a second barrier in the warehouse waits for #989 |
| P5 | One person writes and deploys a pipeline | Deploy needs a second person with `.deploy` who wrote no version since the last deployed one, naming the version reviewed; stored versions are checked again by today's rules | `a_version_reaches_airflow_only_after_a_second_person_deploys_it_req_pipe_10_2_a50e`, `four_eyes_count_per_version`, `four_eyes_cover_every_author_since_the_last_deployed_version`, `deploy_names_the_version_the_reviewer_saw`, `every_consumer_of_a_stored_spec_runs_todays_validator` |
| P6 | A Python node reads credentials or calls out | Isolated runner without secrets and network | Open, #423 |
| P11 | Someone with the webhook token, or a replayed event, imports content as another account or rolls a pipeline back | The payload is a pointer: commit on the default branch, push event of that author, paths from GitLab's compare, files read at that commit, ancestors of the newest commit seen skipped | `a_forged_push_without_its_push_event_imports_nothing_and_posts_no_comment`, `a_commit_not_on_the_default_branch_imports_nothing_and_posts_no_comment`, `a_payload_naming_more_files_than_the_comparison_imports_only_the_comparisons`, `a_push_older_than_a_revert_already_seen_adds_no_version`, `a_later_push_is_never_imported_under_an_earlier_pushers_rights`, `no_payload_field_decides_an_import`, `a_push_with_an_odd_file_name_is_refused_with_a_comment` |
| P12 | A push by an account without the rights gets a pipeline in | The linked account's author key, clearance and Python key apply to every file; one refused file refuses the push | `a_push_without_the_author_key_the_clearance_or_a_linked_account_imports_nothing_and_notifies_req_pipe_13_4_42ca`, `an_account_linked_by_its_gitlab_name_alone_imports_nothing`, `a_disabled_account_imports_nothing` |
| P13 | The comment on the commit mentions people, links issues or tells that a hidden pipeline exists | Problems as inline code, mention only of a valid pusher name, one text for hidden and not cleared | `a_hidden_pipeline_and_a_missing_clearance_read_alike` and the crate's `each_problem_is_written_as_inline_code` |
| P10 | A text of the editor (title, docstring, SQL, code) breaks the file: control characters, line separators, wide characters that shift the formatter's line breaks | Refused by the rules every door shares | `no_character_in_free_text_breaks_the_round_trip`, `a_title_holds_only_characters_of_one_column` |
| P7 | A huge or deeply nested file exhausts the parser | Size cap 256 KiB, at most 200 nodes, line parser without recursion | `files_beyond_the_limits_are_refused_without_reading_them` |
| P8 | Two pipelines write the same table | Deploy refuses a table another deployed pipeline writes, also one left out for a broken source; across curated files `cargo xtask bi-pipelines` | `classes_refuse_what_cannot_be_classed`, `name_key_and_writers_are_checked_across_files`, `a_table_written_by_another_deployed_pipeline_is_refused`, `one_broken_pipeline_never_stops_the_others` |
| P9 | Probing pipelines by key | Hidden and missing answer the same `404`, on reads, on a save and a deploy; a deploy refusal names no node of a hidden pipeline | `hidden_and_missing_pipelines_answer_alike_req_pipe_09_3_3373`, `a_second_problem_does_not_tell_hidden_from_missing`, `a_refusal_names_no_node_of_a_hidden_pipeline` |
| P14 | SQL that passed the check is rewritten on the way to the warehouse: Airflow renders task arguments as Jinja templates (#989) | No text of a pipeline is a template: the DAG factory's operator has no templated field, the plan refuses a query that opens one, and saving refuses `{{`, `{%` and `{#` wherever they stand, also inside strings and comments. Single braces stay allowed (`'{}'::jsonb`) | `nothing_opens_a_template_wherever_it_stands`, `no_mix_of_braces_quotes_and_comments_slips_through_or_panics`, `bi/dags/test_ulb_dags.py` |
| P15 | A source labels the answer of its path with a lower class than the data it carries | The path is bound to a declared `GET` command and the service or class its answer carries; declared services only raise the class | Open, #604 |
