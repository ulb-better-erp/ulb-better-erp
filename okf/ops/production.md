---
type: Policy
title: Production on one host
description: How to run zone N in production - compose.production.yaml, production.env, TLS at the proxy (acme, files, internal), secrets as files, the sign-in start check, and the checks that hold it (#270).
tags: [ops, production, tls, compose, oidc, secrets]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-10T17:10:00Z }
---

# Rules

* **[E]** Host name, certificate and identity provider come from
  environment variables and secrets files (owner, 2026-12-10).
* **[V]** Start: `docker compose -f compose.yaml -f compose.production.yaml
  --env-file deploy/production.env up -d`. `deploy/production.env` is a copy of
  `production.env.example`; it holds settings only. Secrets are files on
  the host: `OIDC_CLIENT_SECRET_PATH` becomes the Docker secret
  `oidc_client_secret` (`OIDC_CLIENT_SECRET_FILE` in app, worker and
  migrate); the certificate lies in `ULB_TLS_DIR`. `deploy/.gitignore` and
  `.dockerignore` keep `deploy/production.env`, `deploy/secrets/` and the
  certificate out.
* **[V]** The proxy (Caddy, `deploy/Caddyfile`) serves
  `https://ULB_HOST` and redirects plain HTTP with `301`. `ULB_TLS_MODE`:
  `acme` (Let's Encrypt or `ULB_ACME_CA`, needs `ULB_ACME_EMAIL` and ports
  80 and 443 reachable), `files` (`cert.pem` and `key.pem`, the
  organisation's certificate), `internal` (Caddy's own CA, tests only).
  Caddy runs without capabilities on 8080/8443, published as
  `ULB_HTTP_PORT`/`ULB_HTTPS_PORT` (80/443); certificates and ACME keys
  live in the volume `caddy-data`. It replaces any `X-Forwarded-For`, as
  in the minimal setup (Z11). Its health check uses a loopback listener
  inside the container (`127.0.0.1:8079`).
* **[V]** `APP_URL` is `https://ULB_HOST`, so the session cookie is
  `Secure` (#204) and HSTS is sent (#267).
* **[V]** A production start on a public `APP_URL` without the identity
  provider stops (`check_sign_in_available` in
  `src/identity/environments.rs`): local accounts are refused there, so
  nobody could sign in. A loopback `APP_URL` (the minimal `docker compose
  up`) still starts.
* **[V]** Privacy notice and imprint (#271): `ULB_LEGAL_DIR` holds the
  organisation's `datenschutz.txt` and `impressum.txt` (plain text, read
  on every request, [LegalLinks](/design/components/legal-links.md)),
  mounted read-only into app, worker and migrate as `LEGAL_PRIVACY_PATH`
  and `LEGAL_IMPRINT_PATH`. A production start on a public `APP_URL`
  without both readable, non-empty texts stops (`src/config/legal.rs`).
  Retention and deletion rules of #271 are still open; real personal data
  only after them [V].
* **[V]** Monitoring: `METRICS_TOKEN_PATH` (token for `/metrics`) and
  `LOG_FORMAT=json` ([monitoring](/ops/monitoring.md), #269).
* **[V]** The live server for chat and Redis come with #277; HA (several
  hosts, Helm) is a later step ([deployment](/ops/deployment.md)).

# Checks

| Rule | Check |
|---|---|
| Required settings are in the template, every template setting is used, no secret values in the template, every Caddyfile variable reaches the proxy | `tests/production_setup.rs` |
| Public production start without sign-in stops | `a_public_production_start_needs_a_sign_in`, `production_on_a_public_address_without_a_sign_in_stops_the_start` |
| Public production start without privacy notice or imprint stops; the texts are shown as headings and paragraphs | `a_public_production_start_needs_both_texts`, `production_on_a_public_address_without_an_imprint_stops_the_start`, `tests/legal.rs`; Production smoke fetches `/datenschutz` and `/impressum` |
| TLS, redirect, Secure cookie and HSTS in the running setup; zones and memory limits of the production files | CI step "Production smoke" in the job "Image" (`compose-zones`, `compose-limits` on the merged files) |
