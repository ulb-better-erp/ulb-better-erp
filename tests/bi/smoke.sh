#!/bin/sh
# Smoke test of the BI platform (compose.bi.yaml, #375), run by the CI job
# "BI platform" against a started stack. Each check is one rule of
# okf/architecture/bi-platform.md that a configuration error would break.
#   tests/bi/smoke.sh [platform origin, default http://localhost:8000]
set -eu
origin=${1:-http://localhost:8000}
compose="docker compose -f compose.yaml -f compose.bi.yaml"
fail() { echo "::error::$*"; exit 1; }

echo "Superset and Airflow answer through the BI proxy only"
curl -fsS -o /dev/null http://127.0.0.1:8088/health || fail "Superset is not reachable at :8088"
curl -fsS -o /dev/null http://127.0.0.1:8089/api/v2/monitor/health || fail "Airflow is not reachable at :8089"

echo "Only the platform may frame Superset"
ancestors=$(curl -fsS -D - -o /dev/null http://127.0.0.1:8088/login/ | tr -d '\r' \
    | sed -n 's/^[Cc]ontent-[Ss]ecurity-[Pp]olicy:.*frame-ancestors \([^;]*\).*/\1/p')
[ "$ancestors" = "$origin" ] || fail "frame-ancestors is '$ancestors', expected '$origin'"

echo "The generated admin passwords sign in; a wrong one does not"
password=$($compose exec -T superset cat /run/bi-secrets/admin_password)
login() {
    curl -s -o /dev/null -w '%{http_code}' -X POST http://127.0.0.1:8088/api/v1/security/login \
        -H 'Content-Type: application/json' -d "{\"username\":\"admin\",\"password\":\"$1\",\"provider\":\"db\"}"
}
[ "$(login "$password")" = 200 ] || fail "Superset admin login failed"
[ "$(login admin)" = 401 ] || fail "Superset accepted the password 'admin'"
airflow=$($compose exec -T airflow-api cat /run/bi-secrets/passwords.json | sed -n 's/.*"admin": *"\([^"]*\)".*/\1/p')
token() {
    curl -s -o /dev/null -w '%{http_code}' -X POST http://127.0.0.1:8089/auth/token \
        -H 'Content-Type: application/json' -d "{\"username\":\"admin\",\"password\":\"$1\"}"
}
[ "$(token "$airflow")" = 201 ] || [ "$(token "$airflow")" = 200 ] || fail "Airflow admin login failed"
case "$(token admin)" in 2*) fail "Airflow accepted the password 'admin'" ;; esac

echo "Each consumer sees only its own secrets directory"
$compose exec -T superset sh -c 'ls /run/bi-secrets' | grep -qx fernet_key && fail "Superset sees Airflow's secrets"
$compose exec -T airflow-api sh -c 'ls /run/bi-secrets' | grep -qx secret_key && fail "Airflow sees Superset's secrets"

echo "Airflow cannot reach Superset's metadata server or the platform's database"
for host in superset-db db; do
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
echo "BI smoke passed"
