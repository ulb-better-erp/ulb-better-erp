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

## Connecting Airflow to the platform

The factory asks the platform's proxy (`ULB_API_URL`, `http://proxy:8080`)
with the `Host` of the platform's own address (`ULB_APP_URL`), and with the
read-only token of a technical account. The app writes that token into
Airflow's volume. Airflow only reads it (`/run/ulb-api`):

    docker compose -f compose.yaml -f compose.bi.yaml exec app \
        /ulb bi:airflow-token airflow@<your-domain> --file /run/bi-airflow/ulb_api_token

The token is never printed, and running the command again replaces it.
In the platform, give the account `bi_platform.pipelines.view` and the
clearance of the pipelines' sources: it reads only what those let it see.
Without the token, Airflow shows no pipeline DAGs.

`tests/bi/smoke.sh` checks this wiring on the started stack:
- Airflow reads the token but cannot change it.
- The factory loads.
- The plan of the demo pipeline (`tests/bi/deployed-demo.json`, pinned by
  `tests/bi_pipelines.rs`) fills `gold_v2.opac_tickets_per_day` on the
  warehouse.
