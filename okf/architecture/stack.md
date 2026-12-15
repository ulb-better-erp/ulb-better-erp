---
type: Architecture
title: Rust stack
description: Proposed libraries and tools for the Rust implementation, each mapped to the requirement or the reference-project practice it serves.
tags: [architecture, rust, laravel-rust, postgres, mcp, sandbox]
status: draft
generated: { by: claude-code/opus-5.5, at: 2026-12-08T17:00:00Z }
sources:
  - id: laravel
    resource: https://laravel.com/rust/docs/installation
    title: Laravel for Rust, installation (beta, docs 0.x), read 2026-12-08
  - id: laravel-structure
    resource: https://laravel.com/rust/docs/structure
    title: Laravel for Rust, directory structure, read 2026-12-08
  - id: laravel-packages
    resource: https://laravel.com/rust/docs/packages
    title: Laravel for Rust, packages and service providers, read 2026-12-08
  - id: rmcp
    resource: https://docs.rs/crate/rmcp/3.12.1
    title: rmcp, the official Rust MCP SDK
  - id: mutants
    resource: https://docs.rs/crate/cargo-mutants/latest/source/README.md
    title: cargo-mutants 26.2.0
  - id: codeql
    resource: https://github.blog/changelog/2025-10-14-codeql-scanning-rust-and-c-c-without-builds-is-now-generally-available
    title: CodeQL Rust generally available (2025-10-14)
  - id: stalwart
    resource: https://alternativeto.net/news/2026/11/open-source-mail-server-stalwart-v1-2-begins-as-drop-in-replacement-for-microsoft-exchange/
    title: Stalwart 1.2, Exchange protocols (2026-11)
---

All entries are **[V]** unless marked. Versions were checked on 2026-12-08.

# Server

| Concern | Choice | Why |
|---|---|---|
| Framework | Laravel for Rust, beta, docs 0.x [^laravel], full stack: server and client [E owner 2026-12-08] | Routing, middleware, sessions, DB, migrations, models, queues, mail, notifications, broadcasting, policies, feature flags, testing helpers; built on Axum and Tokio; Rust 1.99+; CLI `laravel` |
| Database | PostgreSQL (crate feature `database-postgres`, the framework default) [E owner 2026-12-08] | Thousands of concurrent users (C3); `jsonb` for DocType data ([DocType engine](/architecture/doctypes.md)) |
| Realtime | the framework's broadcasting [U: transport not documented on the installation page]; else SSE with PostgreSQL `LISTEN/NOTIFY` | Chat (CHT-01), board updates; stateless app instances scale out |
| Jobs | the framework's queue (database table) | Outbox, mail intake, GitLab webhook processing |
| GitLab | REST + GraphQL client, webhooks into a read model | GRD-01 with TKT-04 speed (C2) |
| Mail and calendar | the platform speaks SMTP and Exchange itself [E owner 2026-12-08]: SMTP out (framework mail [U: driver]), Exchange as client via EWS or Graph (Q7); Stalwart 1.2 as Exchange stand-in in CI [^stalwart] [U] | C4 |
| JS sandbox | QuickJS via `rquickjs`, one isolated worker process per run, tools as host functions only [D] | AUT-06 JavaScript [E], AUT-07 isolation [E]; builds for musl, so the image can be `scratch` (DEP-03, [Deployment](/ops/deployment.md) P1) |
| MCP | `rmcp` 3.x [^rmcp], streamable HTTP, rights of the calling person | GRD-14 [E] |
| Config | fails hard on an invalid value, `NAME` and `NAME_FILE` exclusive | As nova-imperium [E there] |

# Fit with core and bundles

How the framework's structure meets the goal "small core, big feature
bundles" ([Bundles](/architecture/bundles.md)):

* **Fits [V]:** a Laravel for Rust package is a library crate with a
  `ServiceProvider`; in `register` it adds routes, views, migrations,
  commands, events and middleware, and has its own config section
  [^laravel-packages]. So: one bundle = one package crate with one provider;
  the repository root is the application and only composes; `ulb-core`
  stays framework-free.
* **Conflict 1, shared registration file [V]:** the application names each
  provider in `src/app.rs` (`providers.add(...)`) [^laravel-packages], and the root
  `Cargo.toml` gets one dependency line per bundle. Every new bundle would
  edit both files, merge-conflict hotspots. Mitigation: both generated
  (`xtask` from the workspace members), checked in CI, so no PR edits them
  by hand.
* **Conflict 2, Inertia pages in packages [U]:** the packages page does not
  say how a package ships Inertia pages; the app expects
  `resources/js/pages/` [^laravel-structure]. Mitigation: each bundle keeps its
  pages in `crates/bundles/<name>/resources/js/pages/`, a Vite glob or a
  generated index maps them into the app; to verify with a spike.
* **Conflict 3, provider order [V]:** providers run in the order added and
  later ones override earlier ones [^laravel-packages]. The generated list follows
  the dependency order of the bundle graph, so a bundle never silently
  overrides a dependency; a test fails on duplicate route names.
* **Conflict 4, one `app` library [U]:** the application's library is always
  named `app` [^laravel]; tests in `tests/` see only what `src/lib.rs`
  exports [^laravel-structure]. Bundle tests therefore live in the bundle crates.
* **Conflict 5, beta [E accepted]:** breaking changes before 1.0. The
  version is pinned; bundles reach framework APIs that are likely to move
  (Inertia, queue, mail) through thin helpers in `core`.
* **Open [U]:** whether the framework's `src/features.rs` feature flags can
  serve as the per-space switches (G7); whether broadcasting scales across
  several app instances.

# Web client

* **[E]** Laravel for Rust (owner, 2026-12-08). New apps come with
  Inertia, React, TypeScript, Tailwind and Vite Plus [^laravel].
* **[V]** Keep that default: pages are Inertia page components per bundle
  (`crates/bundles/<name>/resources/js/`), the board (BRD-01) and the flow
  map (FLV-04) are React components. Node.js LTS is a build dependency.
* **[V]** Client logic is tested with Vitest and mutated with Stryker, as
  in nova-imperium; server logic with cargo-mutants.
* **[U]** Whether a bundle crate can ship its own Inertia pages and
  migrations, or the framework expects one `resources/` tree per app, is
  not documented on the installation page. If not, the app crate holds
  `resources/js/pages/<bundle>/` folders and a generated page index.

# Tests and checks

| Practice in nova-imperium | Rust equivalent |
|---|---|
| Vitest | `cargo nextest`, `proptest` (fixed seed), `insta` snapshots |
| Stryker, per-file floors | `cargo-mutants` 26.2 [^mutants] with `--in-diff` for PRs, sharded nightly; floors file per source file |
| Coverage 90/85 | `cargo-llvm-cov` |
| ESLint complexity ≤ 10, function ≤ 50 lines | `clippy` `cognitive_complexity`, `too_many_lines` set in `clippy.toml`, `-D warnings` |
| dependency-cruiser | Cargo crate boundaries + a check of the allowed dependency list |
| knip, jscpd | `cargo-udeps` / `cargo-machete`; jscpd also reads Rust |
| pnpm audit | `cargo-deny` (advisories, licences, bans) |
| CodeQL | CodeQL Rust, GA since 2025-10 [^codeql] |
| gitleaks, Trivy | unchanged |
| SQL placeholders gate | sqlx/SeaORM bind parameters; a lint that forbids `format!` into SQL [V] |
| Playwright + axe | unchanged, TypeScript (no maintained Rust binding [U]) |
| - | Load: `goose` (Rust) scenarios, nightly and on demand (S10) |

# AI driver package

* **[V]** `tools/ai-driver` (TypeScript): starts the app with seed data,
  exposes an MCP server with high-level steps (sign in as role, open
  artifact, act, read screen state) on top of Playwright, and records
  traces. Agents use it to try the app and file findings (S10).
* **[V]** It uses only the public UI and the product MCP; no test hooks in
  the server, as in nova-imperium ("Der Server bekommt keinen Testcode").

[^laravel]: laravel.com/rust/docs/installation, read 2026-12-08.
[^laravel-structure]: laravel.com/rust/docs/structure, read 2026-12-08.
[^laravel-packages]: laravel.com/rust/docs/packages, read 2026-12-08.
[^rmcp]: rmcp 3.12.1, docs.rs.
[^mutants]: cargo-mutants 26.2.0 README.
[^codeql]: GitHub changelog 2025-10-14.
[^stalwart]: alternativeto.net news, 2026-11-27.
