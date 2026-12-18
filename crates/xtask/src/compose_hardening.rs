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

use serde_json::{Map, Value};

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
    let Some(services) = config.get("services").and_then(Value::as_object) else {
        return vec!["config has no `services`".to_owned()];
    };
    let root = project_dir.trim_end_matches('/');
    let mut findings = Vec::new();
    for (name, service) in sorted(services) {
        check_service(name, service, root, &mut findings);
    }
    check_files(config, "configs", "config", root, &mut findings);
    check_files(config, "secrets", "secret", root, &mut findings);
    check_volumes(config, &mut findings);
    findings
}

/// The entries of a JSON object, sorted by key.
fn sorted(map: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let mut entries: Vec<_> = map.iter().collect();
    entries.sort_by_key(|(name, _)| *name);
    entries
}

/// The strings of a service's array field, empty when absent.
fn strings<'a>(service: &'a Value, key: &str) -> Vec<&'a str> {
    service
        .get(key)
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// Whether a service's array field has any entry.
fn non_empty(service: &Value, key: &str) -> bool {
    service
        .get(key)
        .and_then(Value::as_array)
        .is_some_and(|items| !items.is_empty())
}

/// All rules of one service, in the order of the module documentation.
fn check_service(name: &str, service: &Value, root: &str, findings: &mut Vec<String>) {
    let security_opt = strings(service, "security_opt");
    if service.get("privileged") == Some(&Value::Bool(true)) {
        findings.push(format!("service `{name}` is privileged"));
    }
    if !strings(service, "cap_drop").contains(&"ALL") {
        findings.push(format!(
            "service `{name}` does not drop all capabilities (`cap_drop: [ALL]`)"
        ));
    }
    if !security_opt.contains(&"no-new-privileges:true") {
        findings.push(format!("service `{name}` lacks `no-new-privileges:true`"));
    }
    for capability in strings(service, "cap_add") {
        let bare = capability.strip_prefix("CAP_").unwrap_or(capability);
        if !CAPABILITIES.contains(&bare) {
            findings.push(format!("service `{name}` adds capability `{capability}`"));
        }
    }
    check_isolation(name, service, &security_opt, findings);
    check_mounts(name, service, root, findings);
}

/// Host namespaces, devices, confinement switched off and privileged builds.
fn check_isolation(name: &str, service: &Value, security_opt: &[&str], findings: &mut Vec<String>) {
    for key in ["pid", "ipc", "uts", "userns_mode", "cgroup", "network_mode"] {
        if service.get(key).and_then(Value::as_str) == Some("host") {
            findings.push(format!(
                "service `{name}` shares the host's `{key}` namespace (`{key}: host`)"
            ));
        }
    }
    for key in ["devices", "device_cgroup_rules"] {
        if non_empty(service, key) {
            findings.push(format!("service `{name}` maps host devices (`{key}`)"));
        }
    }
    for entry in security_opt.iter().filter(|entry| turns_confinement_off(entry)) {
        findings.push(format!("service `{name}` turns off confinement (`{entry}`)"));
    }
    let build = service.get("build").unwrap_or(&Value::Null);
    if build.get("privileged") == Some(&Value::Bool(true)) || non_empty(build, "entitlements") {
        findings.push(format!("service `{name}` builds with privileges"));
    }
}

/// Whether a `security_opt` entry switches seccomp, `AppArmor` or `SELinux` off.
fn turns_confinement_off(entry: &str) -> bool {
    ((entry.starts_with("seccomp") || entry.starts_with("apparmor")) && entry.contains("unconfined"))
        || entry == "label:disable"
        || entry == "label=disable"
}

/// The Docker socket and the bind mounts of one service.
fn check_mounts(name: &str, service: &Value, root: &str, findings: &mut Vec<String>) {
    let mounts = service.get("volumes").and_then(Value::as_array).into_iter().flatten();
    for mount in mounts {
        let field = |key: &str| mount.get(key).and_then(Value::as_str).unwrap_or_default();
        let (source, target) = (field("source"), field("target"));
        if source.contains("docker.sock") || target.contains("docker.sock") {
            findings.push(format!("service `{name}` mounts the Docker socket (`{source}`)"));
        } else if field("type") == "bind" {
            check_bind(
                name,
                source,
                mount.get("read_only") == Some(&Value::Bool(true)),
                root,
                findings,
            );
        }
    }
}

/// One bind mount: read-only and from [`BINDS`].
fn check_bind(name: &str, source: &str, read_only: bool, root: &str, findings: &mut Vec<String>) {
    if !read_only {
        let shown = source
            .strip_prefix(root)
            .and_then(|rest| rest.strip_prefix('/'))
            .unwrap_or(source);
        findings.push(format!("service `{name}` mounts `{shown}` writable from the host"));
    }
    if !allowed(source, root) {
        findings.push(format!(
            "service `{name}` mounts host path `{source}`, which is not in the bind allow-list"
        ));
    }
}

/// Whether a host path is an entry of [`BINDS`] or lies below one, by path
/// component, inside the project directory and without `..`.
fn allowed(path: &str, root: &str) -> bool {
    let Some(rest) = path.strip_prefix(root).and_then(|rest| rest.strip_prefix('/')) else {
        return false;
    };
    if rest.split('/').any(|part| part == ".." || part == ".") {
        return false;
    }
    BINDS
        .iter()
        .any(|entry| rest == *entry || rest.strip_prefix(entry).is_some_and(|tail| tail.starts_with('/')))
}

/// The `file` of every top-level config or secret is in [`BINDS`].
fn check_files(config: &Value, section: &str, noun: &str, root: &str, findings: &mut Vec<String>) {
    let Some(entries) = config.get(section).and_then(Value::as_object) else {
        return;
    };
    for (name, entry) in sorted(entries) {
        if let Some(file) = entry.get("file").and_then(Value::as_str)
            && !allowed(file, root)
        {
            findings.push(format!(
                "{noun} `{name}` reads host file `{file}`, which is not in the bind allow-list"
            ));
        }
    }
}

/// No volume sets a driver or options, none is external.
fn check_volumes(config: &Value, findings: &mut Vec<String>) {
    let Some(volumes) = config.get("volumes").and_then(Value::as_object) else {
        return;
    };
    for (name, volume) in sorted(volumes) {
        let driver = volume.get("driver").and_then(Value::as_str);
        for (key, set) in [
            ("driver", driver.is_some_and(|driver| driver != "local")),
            ("driver_opts", volume.get("driver_opts").is_some()),
        ] {
            if set {
                findings.push(format!(
                    "volume `{name}` sets `{key}`; a volume must not reach host paths"
                ));
            }
        }
        if volume
            .get("external")
            .is_some_and(|external| external == &Value::Bool(true))
        {
            findings.push(format!("volume `{name}` is external"));
        }
    }
}

#[cfg(test)]
#[path = "compose_hardening_tests.rs"]
mod tests;
