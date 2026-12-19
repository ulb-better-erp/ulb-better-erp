# Airflow DAGs of the BI platform

Mounted read-only into Airflow (`compose.bi.yaml`). One generic DAG factory,
`ulb_factory.py`, turns every pipeline the platform lists as deployed
(`GET /api/bi/deployed-pipelines`, #376) into one DAG with one task per
node; no DAG carries its own logic
([BI pipelines](../../okf/architecture/bi-pipelines.md)).

`ulb_plan.py` is the plan without Airflow (standard library only): the SQL
of every node, with the table the platform gave it. Run it on a list to see
or test what Airflow would run:

    python3 -I -B bi/dags/ulb_plan.py deployed.json --plain --fixtures bi/pipelines/fixtures/opac_tickets

`tests/bi_pipelines.rs` runs that script on PostgreSQL;
`test_ulb_dags.py` tests the plan and the factory without Airflow (run by
`tests/bi_pipelines_local.rs`). Airflow skips both as DAG files
(`.airflowignore`).

The factory runs a node's SQL as the warehouse's pipeline login, which
holds the server's file roles (DuckLake needs them). So the platform
refuses every query that calls a function off its allowlist or names a
keyword that writes (`crates/pipeline/src/calls.rs`).
