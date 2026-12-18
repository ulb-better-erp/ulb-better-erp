# ULB-BETTER-ERP

**The AI-native ERP for a university library: a digital twin of all its
services.** One platform to plan, offer and run every service of the
library, and a complete alternative to Jira and Confluence: service
catalog with SLAs, mail ticketing over SMTP and Exchange, requirements,
Kanban boards, OKRs and metrics, people capacity planning, a wiki and BI
dashboards you build by chatting with an LLM. Data confidentiality classes
decide what reaches connections and BI, AI agents work through an MCP
interface, GitLab is the development platform; connections to library
systems such as Alma and more automation follow. Test environment only.

Built with [Laravel for Rust](https://laravel.com/rust/docs) (beta):
Rust 1.99, PostgreSQL, Inertia with React and TypeScript.

## Run with Docker Compose

```shell
docker compose up -d                  # database, app, worker; app on http://localhost:8000
docker compose --env-file demo.env up -d   # demo instance: demo data, local accounts
docker compose run --rm app list      # every command of the `ulb` CLI
```

The first `up` builds the image and writes the secrets into the volume
`secrets`. Settings and limits: `okf/ops/docker.md`.

## Development

```shell
cp .env.example .env          # set DATABASE_URL
npm ci
cargo run -- migrate          # or: laravel migrate
laravel dev                   # or: npm run dev; app on http://127.0.0.1:8000
```

Checks, as the CI runs them:

```shell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace        # needs PostgreSQL (DATABASE_URL)
cargo xtask check-changes
cargo xtask check-log
npm run types:check && npm run check
```

The decisions live in the OKF bundle under `okf/`; start with `AGENTS.md`.

## License

MIT, see `LICENSE`. The application skeleton comes from
[laravel/rust](https://github.com/laravel/rust) (MIT), see
`THIRD_PARTY_NOTICES.md`.
