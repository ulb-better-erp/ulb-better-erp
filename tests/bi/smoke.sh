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
echo "BI smoke passed"
