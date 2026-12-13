#!/bin/sh
# Secrets of the BI platform (compose.bi.yaml, #375), written once into the
# volume `bi-secrets` and never printed. One directory per consumer, owned
# by its user, so Superset cannot read Airflow's secrets and the other way
# round; a container mounts only its own directory (volume subpath).
#   bi-db/     the warehouse server (uid 999): the passwords of its logins
#   superset-db/  Superset's own metadata server (uid 70): its one password
#   superset/  Superset (uid 1000): its secret key, metadata URL, admin password
#   airflow/   Airflow (uid 50000): JWT secret, Fernet key, metadata URL, users
# Run again, it writes only what is missing; a half-written login stops it.
set -eu
umask 077
dir=${1:-/run/bi-secrets}

random() { head -c 32 /dev/urandom | od -An -tx1 | tr -d ' \n'; }

# put FILE VALUE: write VALUE without a trailing newline, only if FILE is missing.
put() {
    [ -e "$1" ] && return 0
    printf '%s' "$2" > "$1.tmp"
    mv "$1.tmp" "$1"
}

# login NAME DATABASE CONSUMER SCHEME SERVER: the password in SERVER/ and the URL in the consumer's
# directory belong together; one without the other is refused.
login() {
    name=$1 db=$2 consumer=$3 scheme=$4 server=$5
    password_file="$dir/$server/${name}_password"
    url_file="$dir/$consumer/${name}_url"
    if [ -e "$password_file" ] && [ ! -e "$url_file" ] || [ ! -e "$password_file" ] && [ -e "$url_file" ]; then
        echo "bi-secrets: only one of $password_file and $url_file exists; restore or remove both" >&2
        exit 1
    fi
    if [ ! -e "$password_file" ]; then
        password=$(random)
        put "$url_file" "$scheme://$name:$password@$server:5432/$db"
        put "$password_file" "$password"
    fi
}

mkdir -p "$dir/bi-db" "$dir/superset-db" "$dir/superset" "$dir/airflow"
put "$dir/bi-db/postgres_password" "$(random)"
# Superset's metadata (its roles, the guest role) lives on its own server:
# the pipeline login can read files of the warehouse server (pg_ducklake on
# local storage needs pg_read_server_files), so nothing of Superset is there.
login superset_meta superset superset postgresql+psycopg2 superset-db
login airflow_meta airflow airflow postgresql+psycopg2 bi-db
# The pipeline login owns the warehouse; Airflow's tasks use it (#376).
login bi_pipeline warehouse airflow postgresql bi-db
put "$dir/superset/secret_key" "$(random)"
put "$dir/superset/admin_password" "$(random)"
put "$dir/airflow/jwt_secret" "$(random)"
put "$dir/airflow/api_secret_key" "$(random)"
# Fernet: 32 bytes, URL-safe base64.
put "$dir/airflow/fernet_key" "$(head -c 32 /dev/urandom | base64 | tr '+/' '-_')"
# Simple auth manager (until OIDC for Airflow, #378): one admin, its password here.
put "$dir/airflow/passwords.json" "{\"admin\": \"$(random)\"}"

chown -R 999:999 "$dir/bi-db"
chown -R 70:70 "$dir/superset-db"
chown -R 1000:1000 "$dir/superset"
chown -R 50000:0 "$dir/airflow"
chmod 0500 "$dir/bi-db" "$dir/superset-db" "$dir/superset" "$dir/airflow"
find "$dir" -type f -exec chmod 0400 {} +
