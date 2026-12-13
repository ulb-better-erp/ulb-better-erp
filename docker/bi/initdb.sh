#!/bin/bash
# First start of the warehouse server (compose.bi.yaml, #375). The image's
# own script (0001) has created pg_ducklake in POSTGRES_DB=warehouse; doing
# that here instead left the ducklake metadata schema without grants for
# its roles, which existed already (found 2026-12-13). Here: Airflow's
# metadata database and the pipeline login. The platform's database and
# Superset's metadata are other servers on other networks.
# Runs once, from the image's entrypoint, before the server listens.
set -euo pipefail
secrets=/run/bi-secrets
password() { cat "$secrets/$1_password"; }

psql -v ON_ERROR_STOP=1 -U postgres -d postgres \
    -v airflow="$(password airflow_meta)" -v pipeline="$(password bi_pipeline)" <<'SQL'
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
-- nothing of Superset or the platform lives here.
GRANT ducklake_superuser, pg_read_server_files, pg_write_server_files TO bi_pipeline;
SQL
# Creating a DuckLake table writes its inlined-data table into the schema
# `ducklake`; the extension's docs say its superuser role may, but 1.0.2
# grants only the tables (found 2026-12-13: commit failed with "permission
# denied for schema ducklake").
psql -v ON_ERROR_STOP=1 -U postgres -d warehouse -c 'GRANT CREATE ON SCHEMA ducklake TO ducklake_superuser;'
