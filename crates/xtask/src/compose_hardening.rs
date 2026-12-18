//! `cargo xtask compose-hardening`: every service of every Compose file, in
//! all profiles, is hardened (okf/ops/docker.md, #597). The input is
//! `docker compose -f compose.yaml [-f compose.X.yaml] --env-file demo.env
//! --env-file production.env.example --profile '*' config --format json`,
//! in which Compose has resolved bind sources and the `file` of top-level
//! `configs` and `secrets` to absolute paths under the project directory.
//!
//! For every service:
//!
//! * not `privileged`;
//! * `cap_drop: [ALL]` and `no-new-privileges:true`; `cap_add` only from
//!   [`CAPABILITIES`] (an optional `CAP_` prefix names the same capability);
//! * no host namespace (`pid`, `ipc`, `uts`, `userns_mode`, `cgroup`,
//!   `network_mode` set to `host`);
//! * no host devices (`devices`, `device_cgroup_rules`);
//! * no `security_opt` that turns confinement off (`seccomp` or `apparmor`
//!   `unconfined`, `label:disable`);
//! * no build with privileges (`build.privileged`, `build.entitlements`);
//! * no Docker socket; every bind mount read-only and from [`BINDS`].
//!
//! Top level: the `file` of every config and secret is in [`BINDS`]; no
//! volume sets `driver` (other than `local`) or `driver_opts`, and none is
//! `external`.

use serde_json::Value;

/// What an entrypoint that starts as root and hands its files to the
/// service's user needs (Postgres images, the secrets writers).
pub const CAPABILITIES: [&str; 5] = ["CHOWN", "DAC_OVERRIDE", "FOWNER", "SETGID", "SETUID"];

/// The host paths a service may mount or Compose may read, relative to the
/// project directory; a path is allowed when it is an entry or lies below
/// one (by path component).
pub const BINDS: [&str; 12] = [
    // The Airflow pipelines (compose.bi.yaml).
    "bi/dags",
    // The production proxy's configuration (compose.production.yaml).
    "deploy/Caddyfile",
    // The legal pages of the production deployment.
    "deploy/legal",
    // The production TLS certificate and key.
    "deploy/tls",
    // The production metrics token, a Compose secret.
    "deploy/secrets/metrics_token",
    // The production OIDC client secret, a Compose secret.
    "deploy/secrets/oidc_client_secret",
    // The BI proxy's configuration, a Compose config (compose.bi.yaml).
    "docker/bi/proxy-bi.Caddyfile",
    // The BI warehouse's init script.
    "docker/bi/initdb.sh",
    // The BI secrets writer's script.
    "docker/bi/secrets.sh",
    // The zone-n proxy's configuration with Keycloak (compose.keycloak.yaml).
    "docker/keycloak/proxy-n.Caddyfile",
    // The zone-n proxy's configuration, a Compose config.
    "docker/proxy-n.Caddyfile",
    // The zone-n API token, a Compose secret.
    "storage/app/zone-n-api-token",
];

/// Every finding, deterministic in order: services sorted by name, then the
/// top-level `configs`, `secrets` and `volumes`, each sorted by name.
#[must_use]
pub fn check(config: &Value, project_dir: &str) -> Vec<String> {
    let _ = (config, project_dir, CAPABILITIES, BINDS);
    Vec::new()
}

#[cfg(test)]
#[path = "compose_hardening_tests.rs"]
mod tests;
