---
type: Policy
title: Deployment with Docker Compose
description: The owner's requirements for images and Compose (scratch base, own CLI, secrets files, SBOM, Trivy, one-command start, demo instance) and how they meet the stack and the zones.
tags: [ops, docker, compose, scratch, sbom, trivy, demo]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:25:00Z }
sources:
  - id: owner
    resource: owner message in the project thread
    title: Message of the owner in this thread, 2026-12-08 17:13 UTC
  - id: rusty-v8-musl
    resource: https://github.com/denoland/rusty_v8/issues/49
    title: rusty_v8 issue on musl builds
---

# Requirements

Source of every **[E]**: [owner], 2026-12-08 17:13 UTC.

| ID | Requirement | Marker |
|---|---|---|
| DEP-01 | A slim Docker Compose with environment variables and secrets files. | [E] |
| DEP-02 | Security audit, SBOM, Trivy and the like. | [E] |
| DEP-03 | Our Dockerfiles use `scratch` as base image; as small and fast as possible. | [E] |
| DEP-04 | Our own CLI in the container as the default command. | [E] |
| DEP-05 | If possible the whole setup starts with `docker compose up`, with all systems, ready to use. | [E] |
| DEP-06 | A demo instance starts with something like `docker compose up --env demo`. | [E] |
| DEP-07 | The minimal and the demo setup run on at most 16 GB RAM and 4 CPU cores: "Es muss aufgesetzt werden können auf max 16gb ram und 4kern cpu." (17:14 UTC), scoped at 17:16 UTC: "Minimal und Demo Setup." | [E] |
| DEP-09 | 16 GB is the maximum; the demo, with complete data sets and complex flows, should preferably use less: "16gb ist Maximum. Gerne nutzt es für die Demo mit vollständigen Datensätzen und komplexen Abläufen weniger." (owner, 17:16 UTC) | [E] |
| DEP-08 | The 2,000 concurrent users apply to a production setup with HA servers, for which Compose files and Helm charts are provided: "Die 2k gilt dann für ein Produktionssetup mit HA Servern etc. Wofür wir dann die Compose und Helm Charts bereitstellen werden." (owner, 17:16 UTC) | [E] |

# Design [D]

* **Image:** multi-stage build; the final stage is `FROM scratch` with one
  static binary (`x86_64-unknown-linux-musl` and `aarch64-unknown-linux-musl`),
  CA certificates, time zone data, the built client assets, and a non-root
  user ID. No shell.
* **CLI as entry point (DEP-04):** the binary is the framework's command
  runner (`laravel` commands plus ours): `ENTRYPOINT ["/ulb"]`, default
  `CMD ["serve"]`; `migrate`, `seed:demo`, `healthcheck`, `user:create` as
  subcommands. Health checks call `/ulb healthcheck` because scratch has
  no curl.
* **Configuration:** every `NAME` setting also accepts `NAME_FILE` for
  Docker secrets; both set is a start error (as in nova-imperium); an
  invalid value stops the start.
* **Compose (DEP-05):** built state in [image and Compose](/ops/docker.md);
  the mail stand-in and the proxy below join with the mail bundle and TLS.
  Target: `docker compose up` starts zone N: app, worker
  (same image, `CMD ["queue:work"]`), PostgreSQL, a mail server stand-in
  (Stalwart, speaks SMTP and EWS, C4), and a reverse proxy. Secrets are
  generated on first start by an `init` service of our own image into a
  volume if missing.
* **Zone V3 (SEC-01..09):** a second Compose profile `v3` with its own
  app, PostgreSQL and network; `docker compose --profile v3 up`. Two
  networks, the N network cannot reach V3.
* **Demo (DEP-06):** Compose has no `--env` flag; the nearest is a profile:
  `docker compose --profile demo up` adds a seeding job with synthetic data
  and switches all bundles on; alternatively `--env-file .env.demo`.
* **GitLab in Compose:** a full GitLab needs several GB of RAM and, for
  GRD-03, an Ultimate licence [U]. It is a separate profile `gitlab`, not
  part of the default `up`; the default uses a GitLab stand-in of our own
  that serves the API calls the gitlab-sync bundle makes (contract-tested
  against a real GitLab nightly).
* **Security gates (DEP-02):** SBOM (CycloneDX) per image with
  `cargo-cyclonedx` and the npm lock, attached to each release; Trivy on
  every image (as in the reference setup); `cargo-deny`, `cargo-audit`,
  gitleaks, CodeQL; image signing with cosign [V].

# Resource budget of the minimal and demo setup (DEP-07) [D]

* The budget applies to one host running `docker compose up` (minimal) or
  `--profile demo` with zone N and the V3 profile together; GitLab and
  Nextcloud profiles are outside it.
* 16 GB is the hard ceiling [E]. Target for the demo with complete seed
  data (every bundle, both zones, synthetic data for several institutes)
  and complex flows running: **8 GB peak** [D].
* Memory limits in the demo Compose: PostgreSQL N 2.5 GB, app N 1 GB,
  worker N 0.5 GB, PostgreSQL V3 1 GB, app and worker V3 1 GB, mail
  stand-in 0.5 GB, proxy 0.25 GB; about 6.75 GB with limits, the rest of
  the 8 GB for the OS and peaks. CPU is shared.
* The peak memory of the demo stack is measured in CI during the seeded
  e2e run and recorded in a budget file, like `budgets.json` of the
  reference project: it may not rise without `owner-review`.
* The load test ([load test](/ops/load-test.md)) ran 2,000 users on one
  4-core, 16 GB host on 2026-12-09 (p95 30 ms at 10 s think time); CI runs
  a 20-user smoke on every pull request.
* On one host the zones are separated by container networks and separate
  databases, not by hardware; the single host is for minimal and demo use
  only, never for real V3 data [D].

# Production setup (DEP-08) [D]

* Two deliverables: a production Compose file for several hosts and a
  Helm chart; same images as the minimal setup.
* App and worker are stateless and run with at least 2 replicas each
  behind a load balancer; sessions and the queue live in PostgreSQL.
* PostgreSQL with a primary and a synchronous standby and automatic
  failover (in Kubernetes an operator such as CloudNativePG [V]); backups
  and restore tests per zone.
* Zone V3 is its own release of the chart in its own namespace and
  cluster or node pool, with NetworkPolicies denying traffic from N; in
  Compose it is a separate host (SEC-03).
* Load target: 2,000 concurrent users (S10, Q4). Assumption [U]: users
  with think time, about one request every 10 to 30 seconds each, so 70 to
  200 requests per second plus chat streams. The full load test needs a
  production-like environment larger than a free CI runner; where it runs
  is open [U].

# Red-team

| # | Conflict | Answer |
|---|---|---|
| P1 | The planned JavaScript sandbox `deno_core` (V8) is hard to link statically with musl (open issue in rusty_v8) [U], so it would block `scratch` | Use QuickJS through `rquickjs` (C, builds for musl) as the sandbox engine; AUT-06 asks for JavaScript, not for V8; one process per run keeps AUT-07 |
| P2 | Laravel for Rust's Inertia server-side rendering needs Node at run time (`bootstrap/ssr/app.js`) | No SSR; the client is built at image build time and served as static files. Static linking of the framework with musl is [U] until the first image build |
| P3 | Exchange cannot run in Compose | Stalwart as stand-in for SMTP and EWS; real Exchange only through configuration |
| P4 | Secrets generated on first start may end up in backups or logs | Generated into a volume with mode 0400, never printed; a start with weak or default secrets refuses outside the demo profile |
| P5 | "Alle Systeme startklar" against a small footprint | Default `up` = app, worker, PostgreSQL, mail stand-in, proxy; heavy systems (GitLab, Nextcloud) are opt-in profiles |
