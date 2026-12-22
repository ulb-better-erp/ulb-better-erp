#!/bin/bash
# First start of the warehouse server (compose.bi.yaml, #375). The image's
# own script (0001) has created pg_ducklake in POSTGRES_DB=warehouse; doing
# that here instead left the ducklake metadata schema without grants for
# its roles, which existed already (found 2026-12-13). Here: Airflow's
# metadata database, the pipeline login, the medallion schemas and one gold
# reader per data class (#376). The platform's database is
# another server on another network.
# Runs once, from the image's entrypoint, before the server listens.
set -euo pipefail
secrets=/run/bi-secrets
password() { cat "$secrets/$1_password"; }

psql -v ON_ERROR_STOP=1 -U postgres -d postgres \
    -v airflow="$(password airflow_meta)" -v pipeline="$(password bi_pipeline)" \
    -v read_v1="$(password bi_read_v1)" -v read_v2="$(password bi_read_v2)" <<'SQL'
CREATE ROLE airflow_meta LOGIN PASSWORD :'airflow';
CREATE DATABASE airflow OWNER airflow_meta;
REVOKE ALL ON DATABASE airflow FROM PUBLIC;
CREATE ROLE bi_pipeline LOGIN PASSWORD :'pipeline';
-- Nobody but its owner connects to `postgres`.
REVOKE ALL ON DATABASE postgres FROM PUBLIC;
REVOKE ALL ON DATABASE warehouse FROM PUBLIC;
GRANT CONNECT, CREATE ON DATABASE warehouse TO bi_pipeline;
-- Writing DuckLake tables on local storage needs the file roles
-- (pg_ducklake docs/access_control.md). Only the pipeline login gets
-- them, never a reader (#376): with them a login reads and writes any file
-- of this server, so it counts as this server's administrator, and
-- nothing of the platform lives here.
GRANT ducklake_superuser, pg_read_server_files, pg_write_server_files TO bi_pipeline;
-- A node's query has limits too: no run holds the server for hours or
-- fills its disk with temporary files (#376 review).
ALTER ROLE bi_pipeline SET statement_timeout = '1h';
ALTER ROLE bi_pipeline SET temp_file_limit = '20GB';
-- Gold readers: read-only sessions, a time limit, a few connections. They
-- get no file role and no DuckLake role (DuckLake ignores table grants,
-- #376), so they read only the plain gold tables granted below.
CREATE ROLE bi_read_v1 LOGIN PASSWORD :'read_v1' CONNECTION LIMIT 10;
CREATE ROLE bi_read_v2 LOGIN PASSWORD :'read_v2' CONNECTION LIMIT 10;
GRANT CONNECT ON DATABASE warehouse TO bi_read_v1, bi_read_v2;
ALTER ROLE bi_read_v1 SET default_transaction_read_only = on;
ALTER ROLE bi_read_v2 SET default_transaction_read_only = on;
ALTER ROLE bi_read_v1 SET statement_timeout = '20s';
ALTER ROLE bi_read_v2 SET statement_timeout = '20s';
SQL
# The medallion layers (okf/architecture/bi-pipelines.md): bronze and silver
# for the pipeline only, gold split per data class (V3 only in zone V3, V4
# never). The schemas belong to postgres, so the pipeline login cannot
# grant a reader more than this.
psql -v ON_ERROR_STOP=1 -U postgres -d warehouse <<'SQL'
REVOKE ALL ON SCHEMA public FROM PUBLIC;
CREATE SCHEMA bronze;
CREATE SCHEMA silver;
CREATE SCHEMA gold_v1;
CREATE SCHEMA gold_v2;
GRANT USAGE, CREATE ON SCHEMA bronze, silver, gold_v1, gold_v2 TO bi_pipeline;
GRANT USAGE ON SCHEMA gold_v1 TO bi_read_v1, bi_read_v2;
GRANT USAGE ON SCHEMA gold_v2 TO bi_read_v2;
ALTER DEFAULT PRIVILEGES FOR ROLE bi_pipeline IN SCHEMA gold_v1 GRANT SELECT ON TABLES TO bi_read_v1, bi_read_v2;
ALTER DEFAULT PRIVILEGES FOR ROLE bi_pipeline IN SCHEMA gold_v2 GRANT SELECT ON TABLES TO bi_read_v2;
SQL
# Creating a DuckLake table writes its inlined-data table into the schema
# `ducklake`; the extension's docs say its superuser role may, but 1.0.2
# grants only the tables (found 2026-12-13: commit failed with "permission
# denied for schema ducklake").
psql -v ON_ERROR_STOP=1 -U postgres -d warehouse -c 'GRANT CREATE ON SCHEMA ducklake TO ducklake_superuser;'
# DuckLake keeps the snapshots of dropped and rebuilt tables for time
# travel; the hourly sweep of the DAG factory expires the ones older than
# this, so the rows of a V4-flagged artifact leave the disk too (B10, #376).
# An hour, so a running task never loses the snapshot it reads.
psql -v ON_ERROR_STOP=1 -U postgres -d warehouse -c "CALL ducklake.set_option('expire_older_than', '1 hour');"
