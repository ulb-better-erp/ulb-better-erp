#!/bin/sh
# Secrets of the BI platform (compose.bi.yaml, #375), written once into the
# volume `bi-secrets` and never printed. One directory per consumer, owned
# by its user, so the warehouse server cannot read Airflow's secrets and the
# other way round; a container mounts only its own directory (volume subpath).
#   bi-db/     the warehouse server (uid 999): the passwords of its logins
#   airflow/   Airflow (uid 50000): JWT secret, Fernet key, metadata URL, users
#   platform/  the platform (uid 65532): the URLs of the gold readers (#376, #412)
#   airflow-api/  shared on purpose (#376): the app (uid 65532) writes Airflow's
#              token for the platform's API (`bi:airflow-token`), Airflow
#              reads it through group 0 (setgid, so every new file gets group
#              0); every Airflow container mounts it read-only (`x-airflow`).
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

mkdir -p "$dir/bi-db" "$dir/airflow" "$dir/platform" "$dir/airflow-api"
put "$dir/bi-db/postgres_password" "$(random)"
login airflow_meta airflow airflow postgresql+psycopg2 bi-db
# The pipeline login owns the warehouse; Airflow's tasks use it (#376).
login bi_pipeline warehouse airflow postgresql bi-db
# One reader per data class (#376): bi_read_v1 reads gold_v1, bi_read_v2
# gold_v1 and gold_v2; the platform picks the reader by the person's
# clearance (#412).
login bi_read_v1 warehouse platform postgres bi-db
login bi_read_v2 warehouse platform postgres bi-db
put "$dir/airflow/jwt_secret" "$(random)"
put "$dir/airflow/api_secret_key" "$(random)"
# Fernet: 32 bytes, URL-safe base64.
put "$dir/airflow/fernet_key" "$(head -c 32 /dev/urandom | base64 | tr '+/' '-_')"
# Simple auth manager (until OIDC for Airflow, #378): one admin, its password here.
put "$dir/airflow/passwords.json" "{\"admin\": \"$(random)\"}"

chown -R 999:999 "$dir/bi-db"
chown -R 50000:0 "$dir/airflow"
chown -R 65532:65532 "$dir/platform"
chmod 0500 "$dir/bi-db" "$dir/airflow" "$dir/platform"
# Airflow's token for the platform's API (#376): the app writes it
# (`bi:airflow-token`), Airflow reads it through the group 0 it runs in.
chown 65532:0 "$dir/airflow-api"
chmod 2750 "$dir/airflow-api"
chgrp -R 0 "$dir/airflow-api"
find "$dir" -path "$dir/airflow-api" -prune -o -type f -exec chmod 0400 {} +
