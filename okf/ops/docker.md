---
type: Policy
title: Container image and Compose
description: How the scratch image is built and checked, the own CLI as entry point, NAME_FILE secrets, and the single-host Compose setup.
tags: [ops, docker, scratch, compose, secrets]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T18:00:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Owner messages of 2026-12-08, 17:13 to 17:19 UTC (DEP-01 to DEP-09 in /ops/deployment.md)
---

# Image (DEP-03, DEP-04)

* **[E]** Final stage `FROM scratch`, as small and fast as possible.
* **[D]** The cargo binary keeps the package name `ulb-better-erp`
  (`target/*/ulb-better-erp`, used by the E2E job and its helpers); only
  the image installs it as `/ulb`. Renaming the cargo binary broke E2E
  setups of parallel pull requests twice (2026-12-08).
* **[D]** Content: one static binary `/ulb` (`x86_64-unknown-linux-musl`,
  release profile with `strip = true`), CA certificates, time zone data,
  the built client assets in `/app/public`, the views, an empty
  `/app/storage` and `/run/ulb-secrets`, both owned by user `65532:65532`.
  No shell, no package manager. Measured 2026-12-08: 78.8 MB before strip,
  59.1 MB after (unpacked); 16.9 MB as `Size` of `docker image inspect` on
  the GitHub runner, whose containerd image store reports the compressed
  content. The budget refers to that runner value.
* **[E]** Entry point is the own CLI: `ENTRYPOINT ["/ulb"]`, default
  `CMD ["serve"]`; every framework and own command runs the same way
  (`docker run IMAGE migrate:safe`, `... secrets:init`, `... list`).
* **[D]** `ulb healthcheck` asks `/up` of the running server (no curl in
  `scratch`); it is the image's `HEALTHCHECK`.
* **[D]** Build stages: `node:24-alpine` for the client, `alpine` for time
  zone data, `rust:1.99-alpine` for the binary; a build fails when `ldd`
  shows a shared library. Base images are pinned by digest through
  Renovate.
* **[E]** Own images only on `ghcr.io`: the project publishes its own
  images (`ghcr.io/ulb-better-erp/ulb-better-erp`) to `ghcr.io` and
  nowhere else. Third-party images are never copied into the project's
  namespace; they stay at their publisher. Owner decision 2026-12-18
  ("Images nur von GHCR" means our own images; copying foreign images is a
  security risk), after PR 718 had mirrored eleven third-party images to
  `ghcr.io/ulb-better-erp/mirror/` and PR 756 reverted it.
  `tests/image_sources.rs` allows nothing but the own image under
  `ghcr.io/ulb-better-erp/` and no workflow that copies a foreign image
  between registries.
* **[D]** Image sources: no image comes from Docker Hub directly. Docker
  Hub images go through `mirror.gcr.io` (`mirror.gcr.io/library/postgres`,
  `mirror.gcr.io/apache/airflow`; Google's mirror, same digests, no
  account), others come from their publisher's registry (`ghcr.io` for
  hadolint, gitleaks, sockudo, Trivy); BuildKit (`driver-opts` of
  `setup-buildx-action`) and the Dockerfile frontend (`# syntax=`) too.
  Exception: `docker.io/pgducklake/pgducklake` (BI warehouse), which
  `mirror.gcr.io` does not cache and no other registry has; it is listed
  with its reason in the test. Reason: on 2026-12-16 from about
  20:15 UTC every CI pull from Docker Hub failed (`429 Too Many Requests`
  on `auth.docker.io`, `authentication required`) and failed every pull
  request at once. `tests/image_sources.rs` reads the workflows, the
  `Dockerfile` and every `compose*.yaml` and fails on a reference without
  a registry host or with `docker.io`. Decided by Claude under the owner's
  delegation.

# Secrets as files

* **[D]** A setting `NAME` can come from a file: `NAME_FILE=/path` sets
  `NAME` to the file content without one trailing line break. The binary
  resolves this before the framework reads its configuration, because the
  image has no shell to do it.
* **[D]** Only the names in `SECRET_NAMES` of `crates/core/src/env_files.rs`
  (`APP_KEY`, `DATABASE_URL`, `REDIS_URL`, `OIDC_CLIENT_SECRET`, `REVERB_APP_KEY`,
  `REVERB_APP_SECRET`); a new secret setting is added there with a test.
  `cargo xtask compose-secrets` refuses a `NAME_FILE` of the app image in
  the secrets volume whose `NAME` is not in that list: the binary would
  leave `NAME` empty without a word (#277). Reason: other `*_FILE` variables belong to other
  programs (`SSL_CERT_FILE` of the image, `PIP_CONFIG_FILE` of a host) and
  stopped the start when every `*_FILE` was read (found 2026-12-08, test
  `file_variables_of_other_programs_are_left_alone`).
* **[D]** `NAME` and `NAME_FILE` both set, or an unreadable file, stops
  the start with an error naming the variable, never the value.
* **[D]** `ulb secrets:init --dir DIR` writes the missing secret files of a
  single host (application key, database password, database URL, and since
  #147 the runtime login's `runtime_db_password` and `runtime_database_url`),
  per consumer (#598): owner-only (0400) for the app image's user 65532,
  `db_password` 0440 with group 65531 (PostgreSQL runs as `70:70` with that
  `group_add`), `live_app_key`, `live_app_secret` and `redis_password` 0440
  with group 65533 (redis, live); nothing is world-readable, and each start
  resets mode and group of existing files (`--groups`). It never
  overwrites and refuses when only one of a password and its URL exists. An
  installation from before #147 gets only the two runtime files. Since #277
  also the live server's `live_app_key` (public, 16 bytes) and
  `live_app_secret` and `redis_password`; each stands alone, an existing
  installation gets just these three. `cargo xtask compose-secrets` refuses
  a service that reads any other file of the volume
  (`ulb_core::secrets::FILES`), a reader outside the app image that reads a
  file the table `READERS` does not grant it or lacks its group, and a
  reader that holds another reader's group.

# Compose, single host (DEP-01, DEP-05, DEP-06, DEP-07)

* **[D]** `compose.yaml` at the root, project name `ulb`:
  `docker compose up -d` starts the minimal setup ready to use,
  `docker compose --env-file demo.env up -d` the demo instance (Compose
  has no `--env`; `--env-file` is the nearest, DEP-06). `demo.env` sets
  `COMPOSE_PROFILES=demo` (adds the seed job), `APP_ENV=demo` and
  `AUTH_LOCAL_ACCOUNTS=true`; the app refuses local accounts outside
  local, testing and demo (sign-in work). With `--env-file`, Compose does
  not read `.env`.
* **[D]** Services, in start order: `secrets` (`ulb secrets:init`, no
  network), `db` (PostgreSQL 18), `migrate` (`ulb migrate:safe
  --runtime-login ulb_app ... --backup-dir /app/storage/backups`, MIG-06, as the owner,
  backing up into the volume `backups` first when migrations are pending,
  [backup](/ops/demo-and-maintenance.md); it then creates or
  renews the runtime login, [database roles](/ops/database-roles.md)), `app`
  (`ulb serve`, port `${ULB_PORT:-8000}`), `worker` (`ulb queue:work`); app and
  worker connect as `ulb_app` (`runtime_database_url`), and
  in the demo profile `seed` (`ulb demo:seed`, [demo data](/ops/demo-and-maintenance.md)). One-shot jobs end
  with exit code 0; `app` and `worker` wait for `migrate`.
* **[V] Live server (#277, Q14 [E]):** `live` (Sockudo 5.3, a
  Pusher-compatible server in Rust, MIT, `ADAPTER_DRIVER=redis`, read-only,
  256 MB) and `redis` (Redis 8, password from `redis_password` on stdin, no
  persistence, user 999, 128 MB). `app` and `worker` publish to
  `http://live:6001` (`BROADCAST_CONNECTION=reverb`, `REVERB_*`, key and
  secret as `NAME_FILE`); the proxy hands the browser's WebSocket path
  `/app/...` to `live` and everything else to `app`, so browsers connect to
  the page's own origin and no other port opens. The browser gets only the
  public key, as the shared prop `live`, at run time (`src/config/live.rs`);
  the image stays the same for every installation. Without the live
  server the app logs a failed publish and the chat reloads every 15 s.
  More `live` replicas share channels through Redis (HA, a later step
  with #270). Zone V3 has no live server yet.
* **[V] Checking the connection:** `docker compose exec app /ulb live:check`
  publishes `live.check` on `private-live-check`; `tests/live/smoke.py`
  subscribes through the proxy with the key and secret and must receive it
  (CI Compose smoke). Without a subscriber, `live:check` still reports
  whether the app reaches the server (exit code 1 and the reason if not).
* **[D]** Only what the code uses today runs. The mail stand-in of
  [deployment](/ops/deployment.md) joins with the mail bundle; TLS at the
  proxy joins with a real host name.
* **[D] Reverse proxy (#160):** `proxy` (Caddy 2.11; zone N with the
  Caddyfile `docker/proxy-n.Caddyfile` (a Compose `configs` file; inline
  content cannot enter a read-only container), which routes `/app/...` to the
  live server since #277; zone V3 `caddy reverse-proxy`,
  read-only, user 65532, 64 MB) is the only service that publishes a port
  (`${ULB_PORT:-8000}` to its 8080). It has a fixed address in a fixed
  subnet (`ULB_N_PROXY_IP`, default `172.30.230.10` in `ULB_N_SUBNET`
  `172.30.230.0/24`), and the app services get exactly that address as
  `TRUSTED_PROXIES` from the same variable (Z11 in
  [zone network](/architecture/zones-network.md)). Caddy replaces any `X-Forwarded-For` of
  its clients with the address it sees, so a forged header is dropped
  twice: by the proxy, and by the app for every peer that is not the proxy.
  Docker hands out container addresses only from `ip_range`
  (`ULB_*_IP_RANGE`, default the upper half `.128/25`), so no other
  container can take the proxy's address after a recreation (found in
  review, 2026-12-09). A fixed subnet can collide with a network of the
  host; then `ULB_*_SUBNET`, `ULB_*_GATEWAY`, `ULB_*_IP_RANGE` and
  `ULB_*_PROXY_IP` change together, and `up` fails closed when they
  disagree.
* **[D] Zone V3 (#160):** profile `v3`: `secrets-v3`, `db-v3`, `migrate-v3`,
  `app-v3`, `worker-v3`, `proxy-v3`, with their own volumes `secrets-v3`
  and `db-v3` and their own network `ulb-zone-v3` (`172.30.231.0/24`, proxy
  `172.30.231.10`). The image is the same `Dockerfile` with
  `--build-arg FEATURES=zone-v3` (`ULB_V3_IMAGE`, default
  `ulb-better-erp-v3:local`). `proxy-v3` publishes on the host's loopback
  only (`${ULB_V3_BIND:-127.0.0.1}:${ULB_V3_PORT:-8003}`): no other machine,
  and no N container through a host port, reaches V3. Requests of the host
  arrive from the gateway of the V3 network, so the default
  `ZONE_V3_ALLOWED_IPS` is `172.30.231.1`. Docker relays every published
  port from that gateway, so binding `proxy-v3` beyond loopback while the
  gateway is admitted would admit every client; `compose-zones` refuses
  it, and such a setup admits the clients' networks instead. The single host is for demo and
  test only, never for real V3 data ([deployment](/ops/deployment.md)).
  Not in `demo.env` [D]: the V3 image doubles the build, so the demo adds
  zone V3 only with `COMPOSE_PROFILES=demo,v3`.
* **[D] V3's token for N's API (#159):** a Compose secret `n_api_token`
  from the host file
  `${ZONE_N_API_TOKEN_PATH:-./storage/app/zone-n-api-token}` (ignored by git and
  by the Docker build context), mounted into every V3 service, `secrets-v3` included,
  because the V3 binary checks it on every start;
  `ZONE_N_API_TOKEN_FILE=/run/secrets/n_api_token`. Zone N issues it:
  `docker compose run --rm -T app zone:reader-token <email> >
  storage/app/zone-n-api-token`. A host file, not a volume, because no volume may be
  shared between the zones; `compose-zones` refuses a secret mounted in
  both zones. The CI smoke starts zone N first, issues the token with
  `zone:reader-token` into that file and then starts zone V3.
* **[D] V3 reaches N's API at the gateway (#213):** `ZONE_N_URL` stays the
  browser link (`http://localhost:8000`); V3's server calls N's API at
  `ZONE_N_API_URL`, by default `http://172.30.231.1:8000`, the gateway of
  the V3 network and the host's published port of zone N. Change it
  together with `ULB_V3_GATEWAY` and `ULB_PORT`. The CI smoke runs
  `docker compose --profile v3 run --rm --no-deps -T app-v3 zone:n-api
  /api/org/kinds` and fails unless N answers with JSON.
* **[D] Writable paths are mounts (found with #273, 2026-12-10):** the
  app services run with a read-only root file system, so every directory
  the Dockerfile hands to the app user (`mkdir -p` under a
  `COPY --chown=65532:65532` source) needs a volume or tmpfs in every
  read-only service of the app image; a service that never writes one
  names it in its label `ulb.unwritten` (the `secrets` jobs:
  `/app/storage/app`). `cargo xtask compose-limits` checks it
  (`crates/xtask/src/compose_storage.rs`), so a new writable directory
  fails CI until it is mounted.
* **[D] Labels:** every service, network and named volume carries
  `ulb.zone` (`n` or `v3`); the proxies also `ulb.role: proxy`.
  `cargo xtask compose-zones` refuses a service on a network or volume of
  the other zone, a `network_mode` other than `none`, a host directory in
  both zones, one image of our build in both zones or a build with the
  wrong `FEATURES` (also an N image used without `build` in V3),
  `volumes_from`, `links`, `ipc` or `pid` across zones or to the host, a
  published port on anything but a proxy, a proxy without fixed address or
  with one inside `ip_range`, a V3 port beyond loopback while the gateway
  is admitted, and an app whose `TRUSTED_PROXIES` is not exactly its
  zone's proxy addresses.
* **Measured 2026-12-09 (local Docker 29):** from a container in
  `ulb-zone-n`, `app-v3`, `db-v3`, `proxy-v3` by name and by address and
  the V3 port on both gateways are unreachable; from `ulb-zone-v3` the
  same probes reach the services. Zone V3 reaches the host's published
  port of zone N through its gateway (`172.30.231.1:8000`), which is the
  one-way direction V3 to N; since #213 the Compose smoke in CI calls N's
  API from `app-v3` there (`ZONE_N_API_URL`).
* **[D]** Settings: environment variables or a `.env` file next to
  `compose.yaml`: `ULB_IMAGE` (default `ulb-better-erp:local`, built from
  the `Dockerfile` on first `up`), `ULB_PORT`, `APP_ENV` (default
  `production`), `APP_URL`, `LOG_LEVEL`, `MAIL_MAILER`,
  `AUTH_LOCAL_ACCOUNTS` (default `false`), and passed through only when
  set: `OIDC_AUTHORIZE_URL`, `OIDC_TOKEN_URL`, `OIDC_USERINFO_URL`,
  `OIDC_CLIENT_ID`. The OIDC client secret goes as a file
  (`OIDC_CLIENT_SECRET_FILE`); wiring it into the `secrets` volume is open. Secrets are files in the named
  volume `secrets`, written once by the `secrets` job and mounted read-only (`APP_KEY_FILE`,
  `DATABASE_URL_FILE`, `POSTGRES_PASSWORD_FILE`); they never appear in
  the Compose file, the environment of `docker inspect` or the logs. A
  named volume instead of a host directory: Docker keeps it readable for
  root only, and `up` needs no file prepared beforehand.
* **[D]** With `APP_ENV=production` the start (every `ulb` command)
  stops when the session cookie would not be `Secure` and the host of
  `APP_URL` is not `localhost`, `127.0.0.1` or `::1` (#204): set `APP_URL`
  to the `https://` address, or `SESSION_SECURE_COOKIE=true` behind a
  TLS proxy. `docker compose up` with its loopback default still starts.
  Rule: `ulb_core::secure_cookie`. Only `production`, as #204 asks;
  `staging` and other names are not checked yet.
* **[D] Storage disk (found 2026-12-10):** the root file system is
  read-only, so the default storage disk `/app/storage/app` is the named
  volume `storage` (`storage-v3` in zone V3) in every app service. Without
  it the files bundle could not store an upload, and the demo seed of the
  files bundle failed in the Compose smoke; the smoke now prints the logs
  of the services whenever a service ends in a wrong state.
* **[D]** Hardening of our containers: read-only root file system,
  `tmpfs` for `storage/framework` and `storage/logs`, all capabilities
  dropped, `no-new-privileges`.
* **[D]** Memory limits per service (app 512 MB, worker 256 MB, db 1 GB,
  proxy 64 MB, one-shot jobs 64 to 128 MB; zone N 2.1 GB, with zone V3
  4.2 GB). Budget in `budgets.json`
  `compose_memory_limit_bytes` = 8 GiB, the demo target of
  [deployment](/ops/deployment.md) under the 16 GB ceiling [E]. Measured
  2026-12-08 after the demo seed: app 23 MB, worker 17 MB, db 44 MB.
* **[D]** The demo seed runs on every demo `up`, so every seeder record is
  found or created (`first_or_create`); found 2026-12-08 when a second
  `up` failed on the unique e-mail index, test `tests/seeders.rs`.

# Checks in CI (jobs "Image build" and "Image")

* hadolint on the `Dockerfile`, warnings fail.
* The images of both zones are built with Buildx (GitHub Actions cache)
  side by side in the job "Image build", one runner each; `image-check`
  runs right after the build, then the job "Image" loads both and runs
  everything below. **[V]** 2026-12-22 (#667, PR 1028): one after the
  other they took 34 to 51 minutes, and an image over the budget failed
  only after 33 to 45; now both jobs take about 33 minutes. Their time
  limits together fit the 60 minutes the merge queue waits
  (`crates/xtask/tests/image_jobs.rs`).
* `cargo xtask image-check` on `docker image inspect`: entry point
  `["/ulb"]`, command `["serve"]`, health check through the CLI, user
  `65532:65532`, size at most `image_bytes` of `budgets.json` (22.5 MB
  [E] 2026-12-16: the release build uses fat LTO with one codegen unit,
  which took the image from 24.07 MB to 19.79 MB and the Image job from
  21 to 38 minutes; the budget sits just above that, so a jump such as
  debug symbols or a shell fails at once and growth by features is looked
  at every few bundles; [D] 2026-12-17: 20.51 MB with `strategy-okr`,
  raised to 21 MB; [D] 2026-12-19: 21.54 MB with the requirement chain, raised to 22 MB; [D] 2026-12-20: 22.01 MB with the hidden-unit checks of #600, raised to 22.5 MB, PR 754;
  2026-12-22: 22.7 MB, then 22.9 MB, PR 1023). The budget is raised only
  with `owner-review`. V3 is the larger image, about 25 kB more than N
  (22.75 MB on 2026-12-23). `image-check` warns when less than 300 kB of
  room is left, so a raise is prepared before a pull request fails: six
  runs failed on the budget on 2026-12-22.
* `/bin/sh` must not start in the image; `ulb list` must answer;
  `ulb healthcheck` must fail without a server.
* The zone V3 image is built from the same `Dockerfile` with
  `FEATURES=zone-v3` and passes the same `image-check`. On its own
  runner it compiles every crate itself: about 8 runner minutes more than
  after the N build, for the shorter wait.
* `cargo xtask compose-limits`: every service of the demo configuration
  with zone V3 has a memory limit, and the sum stays within the budget;
  no read-only service gets a config or secret as inline `content` or
  `environment`, which `config` accepts and `up` refuses (#277);
  `cargo xtask compose-zones` and `cargo xtask compose-secrets` on the
  same configuration (see Labels and Secrets as files).
* `cargo xtask compose-hardening` (#597,
  `crates/xtask/src/compose_hardening.rs`) on `compose.yaml` alone and
  with each `compose.*.yaml`, all profiles (`--profile '*'`), rendered
  with `--no-env-resolution` and the values of `demo.env` and
  `production.env.example`. **[V]** Every service of every file, because
  the preview host deploys `main` every 5 minutes: a merged service with
  host access is root on that host. Each service drops all capabilities,
  sets `no-new-privileges:true` and adds back only `CHOWN`,
  `DAC_OVERRIDE`, `FOWNER`, `SETGID`, `SETUID` (what an entrypoint needs
  that starts as root and hands files to its user, as Postgres does); no
  `privileged`, no host or foreign-container namespace, no devices, no
  `security_opt` beyond an allow-list, no Docker socket, no `provider`
  service, no privileged build or hook. Host paths (read-only binds,
  config and secret files, `env_file`, build contexts) only from the
  `BINDS` allow-list in that file, also with links resolved; volumes and
  networks never reach the host (`driver_opts`, `external`, a driver
  other than `local` or `bridge`). A new bind is a new line in that
  list. No Compose file uses `include` or `extends.file`, since a pull
  request that changes only `okf/` skips the job "Image"
  (`crates/xtask/tests/compose_hardening_workflow.rs`, which also fails
  for a Compose file that the step's glob does not render).
* Compose smoke on the built image: minimal `up`, then demo `up` twice on
  the same volumes; `cargo xtask compose-state` until every container is
  running and healthy or exited with code 0, `/up` answers 200, the live
  smoke receives `live:check` through the proxy (#277), memory per
  container is printed.
* Zone V3 smoke (`--profile v3`): all containers healthy, `/up` and
  `/login` answer the host on port 8003; a probe from `ulb-zone-n` reaches
  nothing of zone V3 (names, addresses, the V3 port on both gateways),
  while the same probe from `ulb-zone-v3` reaches `app-v3` and `db-v3`
  (control); a container inside the V3 network but outside the admitted
  addresses sends `X-Forwarded-For: 172.30.231.1` through `proxy-v3` and
  straight to `app-v3` and gets `403` both times.

# BI platform (compose.bi.yaml, #375)

Design: [BI platform](/architecture/bi-platform.md). Started on top of the
single-host setup: `docker compose -f compose.yaml -f compose.bi.yaml up -d`.

* **[V]** Own file, not a profile of `compose.yaml`: the platform's
  configuration and its checks stay as they are, and an operator who does
  not want BI never pulls its images.
* **[V]** Services, all labelled `ulb.stack: bi`: `bi-secrets` (one-shot),
  `bi-db` (pg_ducklake 1.0.2 on Postgres 18: the warehouse and Airflow's
  metadata), `airflow-init`, `airflow-api`, `airflow-scheduler`
  (LocalExecutor) and `airflow-dag-processor` (3.4.1), `proxy-bi` (Caddy).
  Images pinned by digest; Renovate updates the digests.
* **[E]** No Superset since 2026-12-16 (owner): dashboards are native in
  the platform ([BI platform](/architecture/bi-platform.md), #377).
  `cargo xtask bi-compose` refuses a service that runs it again.
* **[V]** Own origin: Airflow at `:8089` through `proxy-bi` (fixed address
  `172.30.232.10`); never under the platform's origin, so a script fault
  in it cannot act as the platform.
* **[V]** Networks: `bi` (the BI services, `proxy-bi`, and the platform's
  `proxy`, through which Airflow reaches the platform's API in #376). No
  BI service shares a network with `db`, `app` or `worker`; the read path
  of the platform to gold comes with #412.
* **[D]** The pipeline login is administrator of `bi-db` (found
  2026-12-13): DuckLake on local storage needs `pg_read_server_files` and
  `pg_write_server_files`, with which it reads and writes any file of that
  server. So nothing of the platform lives on that server.
* **[D]** pg_ducklake is created by the image in `POSTGRES_DB=warehouse`;
  created later by our script, the `ducklake` schema lacked the grants for
  the extension's roles, and its superuser role lacks `CREATE` on that
  schema in 1.0.2 (both found 2026-12-13), so `docker/bi/initdb.sh`
  grants it.
* **[V]** Secrets: `docker/bi/secrets.sh` writes them once into the volume
  `bi-secrets`, one directory per consumer and owned by its user
  (`bi-db/`, `airflow/`); each consumer mounts
  only its directory (`volume.subpath`, Docker 26 or newer). Airflow reads
  them through its `_CMD` options. No default password: Airflow's admin
  password is generated (`.../airflow/passwords.json`).
* **[V]** One shared directory on purpose, `airflow-api/` (#376): the app
  (uid and gid 65532) writes Airflow's reader token for the platform's
  API there with `bi:airflow-token`; every Airflow container (`x-airflow`)
  mounts it read-only and reads it through group 0. The directory is
  65532:0 with mode 2750, so a new file gets group 0 (found by review
  2026-12-20: without setgid the token had group 65532 and Airflow could
  not read it); the command refuses a file whose group differs from its
  directory's.
* **[V]** Memory: limits add up to at most
  `compose_bi_memory_limit_bytes` of `budgets.json` = 6 GiB **[E]**
  (owner, 2026-12-13 19:22 UTC: "6 GB" extra on the server). Measured 2026-12-13 after the start, idle: scheduler
  451 MB, API 254 MB, DAG processor 228 MB, bi-db 114 MB. Without
  Superset (2026-12-16) the limits add up to well under the budget; the
  budget stays for the platform's later BI work.
* **[U]** Airflow keeps its simple auth manager until the view of #378.

Checks (CI job "BI platform"):

* `cargo xtask compose-zones` on the configuration with `compose.bi.yaml`;
  a service of our binary trusts exactly the proxies that share a network
  with it (per network since #375), so the second proxy needs no change of
  the app's `TRUSTED_PROXIES`.
* `cargo xtask bi-compose` (`crates/xtask/src/compose_bi.rs`): images and
  every `FROM` pinned by digest; no secret as a value; `cap_drop: [ALL]`,
  `no-new-privileges`, `cap_add` only `CHOWN`, `DAC_OVERRIDE`, `FOWNER`,
  `SETGID`, `SETUID`; no network shared with a service outside the BI stack
  but a proxy; `ulb.bi.only` limits who meets a restricted server; no
  replaced component (Superset); every reader
  of `bi-secrets` mounts a subpath; memory within the budget.
* Smoke (`tests/bi/smoke.sh`): all services healthy, Airflow answers
  through `proxy-bi` and nothing at the old Superset port, the generated
  password signs in and `admin` does not, no consumer sees another's
  secrets, Airflow does not reach `db`, the
  pipeline login writes and reads a DuckLake table.

# Security scans and SBOM (DEP-02)

* **[D]** The binary is built with `cargo auditable`, which embeds the
  dependency list; without it Trivy and the SBOM see no Rust crate in a
  `scratch` image (checked 2026-12-08: 0 targets before, 341 crates after).
* **[D]** Trivy (CLI image pinned by digest, no third-party action) in the
  job "Image":
  * image: vulnerabilities and secrets, HIGH and CRITICAL with a fix fail;
  * repository: `Cargo.lock`, `package-lock.json`, the `Dockerfile`
    (misconfiguration) and secrets, same threshold.
* **[D]** SBOM: CycloneDX from the image, uploaded as artifact `sbom`
  (30 days); the job fails when it lists fewer than 100 Rust crates. The
  release workflow (#112) attaches it to each release.
* Also in CI, unchanged: `cargo deny check advisories bans sources`,
  `npm audit --audit-level=high`, gitleaks, CodeQL (`security-extended`).
* **[U]** Image signing with cosign follows with the release workflow.

# Open

* **[U]** Image build time in CI: the Rust build runs inside Docker without
  a dependency cache layer; measure, then decide on cargo-chef or cache
  mounts.
* **[U]** `aarch64` image: not built yet.
* **[U]** Playwright against the container instead of the debug build, and
  peak memory under load as a budget, follow with the load test.
* Production layout (multi-host Compose, Helm chart, HA PostgreSQL) is a
  later pull request.
