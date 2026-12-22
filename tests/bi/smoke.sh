#!/bin/sh
# Smoke test of the BI platform (compose.bi.yaml, #375), run by the CI job
# "BI platform" against a started stack. Each check is one rule of
# okf/architecture/bi-platform.md that a configuration error would break.
#   tests/bi/smoke.sh
set -eu
compose="docker compose -f compose.yaml -f compose.bi.yaml"
fail() { echo "::error::$*"; exit 1; }

echo "Airflow answers through the BI proxy only; no Superset port"
curl -fsS -o /dev/null http://127.0.0.1:8089/api/v2/monitor/health || fail "Airflow is not reachable at :8089"

if curl -s -o /dev/null --max-time 3 http://127.0.0.1:8088/; then fail "something answers at :8088 (Superset was removed, #377)"; fi

echo "The generated admin password signs in; a wrong one does not"
airflow=$($compose exec -T airflow-api cat /run/bi-secrets/passwords.json | sed -n 's/.*"admin": *"\([^"]*\)".*/\1/p')
token() {
    curl -s -o /dev/null -w '%{http_code}' -X POST http://127.0.0.1:8089/auth/token \
        -H 'Content-Type: application/json' -d "{\"username\":\"admin\",\"password\":\"$1\"}"
}
[ "$(token "$airflow")" = 201 ] || [ "$(token "$airflow")" = 200 ] || fail "Airflow admin login failed"
case "$(token admin)" in 2*) fail "Airflow accepted the password 'admin'" ;; esac

echo "Each consumer sees only its own secrets directory"
$compose exec -T bi-db sh -c 'ls /run/bi-secrets' | grep -qx fernet_key && fail "bi-db sees Airflow's secrets"
$compose exec -T airflow-api sh -c 'ls /run/bi-secrets' | grep -qx postgres_password && fail "Airflow sees the warehouse's superuser password"

echo "Airflow cannot reach the platform's database"
for host in db; do
    if $compose exec -T airflow-api python -c "import socket,sys; socket.create_connection(('$host', 5432), 3)" 2> /dev/null; then
        fail "airflow-api reaches $host:5432"
    fi
done

echo "The pipeline login writes and reads a DuckLake table"
$compose exec -T bi-db psql -v ON_ERROR_STOP=1 -q -U bi_pipeline -d warehouse <<'SQL' || fail "DuckLake write failed"
CREATE SCHEMA smoke;
CREATE TABLE smoke.t (a int) USING ducklake;
INSERT INTO smoke.t VALUES (1);
DO $$ BEGIN IF (SELECT count(*) FROM smoke.t) <> 1 THEN RAISE EXCEPTION 'read back failed'; END IF; END $$;
DROP TABLE smoke.t;
DROP SCHEMA smoke;
SQL
echo "Each gold reader reads only the gold schemas of its class (B4, #376)"
sql() { $compose exec -T bi-db psql -v ON_ERROR_STOP=1 -qtA -U "$1" -d warehouse -c "$2"; }
sql bi_pipeline "CREATE TABLE bronze.smoke (doc json) USING ducklake; CREATE TABLE silver.smoke (a int) USING ducklake;
    CREATE TABLE gold_v1.smoke AS SELECT 1 AS a; CREATE TABLE gold_v2.smoke AS SELECT 2 AS a;" || fail "the pipeline cannot write the layers"
allowed() { sql "$1" "SELECT count(*) FROM $2" > /dev/null 2>&1; }
for case in "bi_read_v1 gold_v1 yes" "bi_read_v1 gold_v2 no" "bi_read_v2 gold_v1 yes" "bi_read_v2 gold_v2 yes" \
    "bi_read_v1 bronze no" "bi_read_v1 silver no" "bi_read_v2 bronze no" "bi_read_v2 silver no"; do
    set -- $case
    if allowed "$1" "$2.smoke"; then got=yes; else got=no; fi
    [ "$got" = "$3" ] || fail "$1 reading $2: expected $3, got $got"
done
for reader in bi_read_v1 bi_read_v2; do
    sql "$reader" "CREATE TABLE gold_v1.mine (a int)" > /dev/null 2>&1 && fail "$reader creates tables"
    [ "$(sql "$reader" "SHOW default_transaction_read_only")" = on ] || fail "$reader sessions are not read-only"
done
sql bi_pipeline "DROP TABLE bronze.smoke, silver.smoke, gold_v1.smoke, gold_v2.smoke" || fail "cleanup failed"

echo "Only the pipeline login holds a file or DuckLake role"
holders=$(sql postgres "SELECT string_agg(m.rolname, ',') FROM pg_roles m
    WHERE m.rolcanlogin AND m.rolname NOT IN ('postgres', 'bi_pipeline') AND EXISTS (SELECT 1 FROM pg_roles g
      WHERE (g.rolname LIKE 'ducklake%' OR g.rolname IN ('pg_read_server_files', 'pg_write_server_files', 'pg_execute_server_program'))
        AND pg_has_role(m.oid, g.oid, 'MEMBER'))")
[ -z "$holders" ] || fail "logins with a file or DuckLake role: $holders"
echo "Airflow reads the platform's token that the app writes, and cannot change it (#376)"
# As the app runs: user and group 65532; the directory hands group 0 on.
$compose run --rm --no-deps -T --user 65532:65532 --entrypoint sh bi-secrets -c \
    'umask 0227; printf %s smoke-token > /run/bi-secrets/airflow-api/ulb_api_token' || fail "the app's side cannot write the token"
[ "$($compose exec -T airflow-api stat -c %g /run/ulb-api/ulb_api_token)" = 0 ] || fail "the token does not get Airflow's group 0"
[ "$($compose exec -T airflow-api cat /run/ulb-api/ulb_api_token)" = smoke-token ] || fail "Airflow cannot read its token"
$compose exec -T airflow-api sh -c 'echo x > /run/ulb-api/ulb_api_token' 2> /dev/null && fail "Airflow can change its token"
$compose exec -T airflow-api sh -c 'ls /run/ulb-api' | grep -qvx ulb_api_token && fail "Airflow sees more than its token"
$compose exec -T bi-db sh -c 'test -e /run/ulb-api || test -e /run/bi-secrets/airflow-api || test -e /run/bi-secrets/ulb_api_token' &&
    fail "bi-db sees Airflow's token"
$compose run --rm --no-deps -T --user 0:0 --entrypoint sh bi-secrets -c 'rm /run/bi-secrets/airflow-api/ulb_api_token'

echo "The DAG factory loads without import errors"
errors=$($compose exec -T airflow-dag-processor airflow dags list-import-errors -o plain 2>&1 || true)
echo "$errors" | grep -q ulb_ && fail "the DAG factory does not load: $errors"
[ "$($compose exec -T airflow-scheduler sh -c 'echo $ULB_API_URL')" = http://proxy:8080 ] || fail "Airflow does not know the platform's proxy"

echo "The factory's plan of the demo pipeline runs on the warehouse: DuckLake bronze and silver, gold_v2 (#376)"
script=$(python3 -I -B bi/dags/ulb_plan.py tests/bi/deployed-demo.json --fixtures bi/pipelines/fixtures/opac_tickets) \
    || fail "the factory cannot plan the demo pipeline"
rows=$(printf 'SET client_min_messages = warning;\nBEGIN;\n%s\nSELECT count(*) FROM gold_v2.opac_tickets_per_day;\nROLLBACK;\n' "$script" |
    $compose exec -T bi-db psql -v ON_ERROR_STOP=1 -qtA -U bi_pipeline -d warehouse) || fail "the demo pipeline fails on the warehouse"
rows=$(printf "%s\n" "$rows" | tail -n 1) # the script prints the counts of the DuckLake cleanup first
[ "$rows" = 3 ] || fail "the demo gold table holds $rows rows, expected 3"

echo "Every reader tries every table of the filled warehouse: gold up to its class only (B4, #376)"
printf 'SET client_min_messages = warning;\n%s\n' "$script" |
    $compose exec -T bi-db psql -v ON_ERROR_STOP=1 -qtA -U bi_pipeline -d warehouse > /dev/null || fail "the demo pipeline does not commit"
tables=$(sql postgres "SELECT n.nspname || '.' || c.relname FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE c.relkind = 'r' AND (n.nspname IN ('bronze', 'silver') OR n.nspname ~ '^gold_v[0-9]+$') ORDER BY 1")
[ "$(echo "$tables" | wc -l)" = 3 ] || fail "the demo should leave 3 tables, found: $tables"
for table in $tables; do
    for level in 1 2; do
        case "$table" in gold_v[1-$level].*) want=yes ;; *) want=no ;; esac
        if allowed "bi_read_v$level" "$table"; then got=yes; else got=no; fi
        [ "$got" = "$want" ] || fail "bi_read_v$level reading $table: expected $want, got $got"
    done
done
lake=$(sql postgres "SELECT string_agg(n.nspname || '.' || c.relname, ',') FROM pg_class c
    JOIN pg_namespace n ON n.oid = c.relnamespace JOIN pg_am a ON a.oid = c.relam
    WHERE n.nspname ~ '^gold_v[0-9]+$' AND a.amname = 'ducklake'")
[ -z "$lake" ] || fail "gold tables in DuckLake, which ignores grants: $lake"

echo "The sweep drops every table no deployed pipeline writes, and DuckLake forgets their rows (B10, #376)"
[ "$(sql postgres "SELECT value FROM ducklake.options() WHERE option_name = 'expire_older_than'")" = "1 hour" ] ||
    fail "initdb.sh does not set DuckLake's snapshot retention"
# Enough rows for a Parquet file, beyond DuckLake's inlining.
sql bi_pipeline "CREATE TABLE bronze.smoke_big (n int, s text) USING ducklake;
    INSERT INTO bronze.smoke_big SELECT g, 'FLAGGED-ROW' FROM generate_series(1, 200000) g;" > /dev/null || fail "no big DuckLake table"
files=$($compose exec -T bi-db sh -c 'find /var/lib/postgresql -name "*.parquet"') || fail "cannot list the lake's files"
[ -n "$files" ] || fail "the big table wrote no Parquet file, so the check below proves nothing"
sql bi_pipeline "CALL ducklake.set_option('expire_older_than', '0 seconds')" || fail "cannot shorten the retention"
echo '[]' > "${TMPDIR:-/tmp}/ulb-none.json"
{ echo 'SET client_min_messages = warning;'; python3 -I -B bi/dags/ulb_plan.py "${TMPDIR:-/tmp}/ulb-none.json" --retention '0 seconds'; } |
    $compose exec -T bi-db psql -v ON_ERROR_STOP=1 -qtA -U bi_pipeline -d warehouse > /dev/null || fail "the sweep fails"
left=$(sql postgres "SELECT count(*) FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace
    WHERE c.relkind = 'r' AND (n.nspname IN ('bronze', 'silver') OR n.nspname ~ '^gold_v[0-9]+$')")
[ "$left" = 0 ] || fail "$left tables stay after the sweep of an empty plan"
kept=$(sql postgres "SELECT (SELECT count(*) FROM ducklake.ducklake_data_file) + (SELECT count(*) FROM ducklake.ducklake_inlined_data_tables)")
[ "$kept" = 0 ] || fail "DuckLake keeps $kept data files or inlined tables of dropped tables"
files=$($compose exec -T bi-db sh -c 'find /var/lib/postgresql -name "*.parquet"') || fail "cannot list the lake's files"
[ -z "$files" ] || fail "Parquet files of dropped tables stay on disk: $files"
sql bi_pipeline "CALL ducklake.set_option('expire_older_than', '1 hour')" || fail "cannot restore the retention"

echo "BI smoke passed"
