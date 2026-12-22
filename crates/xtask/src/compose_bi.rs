//! `cargo xtask bi-compose <config.json> <budgets.json> [Dockerfile ...]` on
//! `docker compose -f compose.yaml -f compose.bi.yaml --profile demo config
//! --format json`: the services of the BI platform (`ulb.stack: bi`,
//! okf/architecture/bi-platform.md, #375) keep to the rules below. The zone
//! rules (published ports, fixed proxy addresses) are [`super::zones`].
//!
//! * every image is pinned by digest (`@sha256:`), or built from a Dockerfile
//!   whose every `FROM` is; Renovate updates both;
//! * no secret is a value: an environment variable whose name says
//!   password, secret, key or token is empty or ends in `_FILE` or `_CMD`;
//! * all capabilities dropped and `no-new-privileges`; `cap_add` only what
//!   an image's entrypoint needs to hand files to its user;
//! * a BI service shares a network only with BI services and proxies, never
//!   with the platform's database or app; the one exception is a network
//!   labelled `ulb.bi.readers: a,b` (the platform reading gold, #412): it is
//!   `internal`, names only the platform's app (never its database or a
//!   BI service), joins exactly one BI service and, besides it, only `a`
//!   and `b`;
//! * a service labelled `ulb.bi.only: a,b` shares networks only with `a` and
//!   `b` (for a server that Airflow, whose pipeline login can read the
//!   warehouse server's files, must not meet);
//! * no service runs a component the owner replaced (Superset, by native
//!   dashboards, 2026-12-16, #377), by service name, image or Dockerfile;
//! * the secrets volume is mounted with a `subpath` by every reader, so no
//!   consumer reads another's directory; only the writer (`ulb.bi.role:
//!   secrets`) mounts it whole;
//! * every BI service has a memory limit, and together they stay within
//!   `compose_bi_memory_limit_bytes` of `budgets.json`.

use std::collections::BTreeSet;

use serde_json::Value;

/// The stack label and its value.
pub const STACK: &str = "ulb.stack";
const BI: &str = "bi";
const ONLY: &str = "ulb.bi.only";
const READERS: &str = "ulb.bi.readers";
/// The only services a reader network may name: the platform's app,
/// which reads gold with the read logins (#412).
const MAY_READ: [&str; 1] = ["app"];
const BI_ROLE: &str = "ulb.bi.role";
const SECRETS_VOLUME: &str = "bi-secrets";
const SECRET_WORDS: [&str; 4] = ["PASSWORD", "SECRET", "KEY", "TOKEN"];
/// Components the owner replaced, with what replaced them; matched without
/// case in a service's name, image and Dockerfile.
const REPLACED: [(&str, &str); 1] = [("superset", "native dashboards since 2026-12-16 (#377)")];

fn label<'a>(service: &'a Value, name: &str) -> Option<&'a str> {
    service
        .get("labels")
        .and_then(|labels| labels.get(name))
        .and_then(Value::as_str)
}

fn is_bi(service: &Value) -> bool {
    label(service, STACK) == Some(BI)
}

fn is_proxy(service: &Value) -> bool {
    label(service, super::zones::ROLE) == Some("proxy")
}

fn networks(service: &Value) -> BTreeSet<&str> {
    service
        .get("networks")
        .and_then(Value::as_object)
        .map(|map| map.keys().map(String::as_str).collect())
        .unwrap_or_default()
}

fn strings(value: Option<&Value>) -> Vec<&str> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// The `FROM` images of a Dockerfile that are not pinned by digest.
#[must_use]
pub fn unpinned_from(dockerfile: &str) -> Vec<String> {
    dockerfile
        .lines()
        .map(str::trim)
        .filter(|line| line.len() > 5 && line[..5].eq_ignore_ascii_case("FROM "))
        .filter_map(|line| {
            line.split_whitespace()
                .find(|word| !word.starts_with("--") && !word.eq_ignore_ascii_case("FROM"))
        })
        .filter(|image| !image.contains("@sha256:"))
        .map(str::to_owned)
        .collect()
}

/// Whether an environment variable's name says it holds a secret.
fn secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    SECRET_WORDS.iter().any(|word| upper.contains(word)) && !upper.ends_with("_FILE") && !upper.ends_with("_CMD")
}

fn bytes(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// Images: pinned by digest, or built from a Dockerfile whose every `FROM` is.
fn check_image(name: &str, service: &Value, dockerfiles: &[(String, String)], problems: &mut Vec<String>) {
    match (service.get("build"), service.get("image").and_then(Value::as_str)) {
        (Some(build), _) => {
            let file = build.get("dockerfile").and_then(Value::as_str).unwrap_or("Dockerfile");
            match dockerfiles.iter().find(|(path, _)| path.ends_with(file)) {
                Some((path, text)) => problems.extend(
                    unpinned_from(text)
                        .into_iter()
                        .map(|image| format!("service `{name}`: `FROM {image}` in {path} is not pinned by digest")),
                ),
                None => problems.push(format!(
                    "service `{name}` is built from `{file}`, which was not given to the check"
                )),
            }
        }
        (None, Some(image)) if !image.contains("@sha256:") => {
            problems.push(format!("service `{name}`: image `{image}` is not pinned by digest"));
        }
        (None, None) => problems.push(format!("service `{name}` has no image")),
        _ => {}
    }
}

/// No component that the owner replaced.
fn check_replaced(name: &str, service: &Value, problems: &mut Vec<String>) {
    let fields = [
        Some(name),
        service.get("image").and_then(Value::as_str),
        service.pointer("/build/dockerfile").and_then(Value::as_str),
    ];
    for (component, by) in REPLACED {
        if fields
            .iter()
            .flatten()
            .any(|field| field.to_lowercase().contains(component))
        {
            problems.push(format!("service `{name}` runs `{component}`, which was replaced: {by}"));
        }
    }
}

/// No secret as a value in the environment.
fn check_environment(name: &str, service: &Value, problems: &mut Vec<String>) {
    for (key, value) in service
        .get("environment")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let empty = value.is_null() || value.as_str().is_some_and(str::is_empty);
        if secret_name(key) && !empty {
            problems.push(format!(
                "service `{name}`: `{key}` holds a value; give secrets as a file (`_FILE`, `_CMD`)"
            ));
        }
    }
}

/// Capabilities dropped, no new privileges, only file-handing ones added.
fn check_privileges(name: &str, service: &Value, problems: &mut Vec<String>) {
    if !strings(service.get("cap_drop")).contains(&"ALL") {
        problems.push(format!(
            "service `{name}` does not drop all capabilities (`cap_drop: [ALL]`)"
        ));
    }
    if !strings(service.get("security_opt")).contains(&"no-new-privileges:true") {
        problems.push(format!("service `{name}` lacks `no-new-privileges:true`"));
    }
    for capability in strings(service.get("cap_add")) {
        if !super::hardening::CAPABILITIES.contains(&capability) {
            problems.push(format!("service `{name}` adds capability `{capability}`"));
        }
    }
}

/// Every reader mounts only its own directory of the secrets volume.
fn check_secret_mounts(name: &str, service: &Value, problems: &mut Vec<String>) {
    if label(service, BI_ROLE) == Some("secrets") {
        return;
    }
    for mount in service.get("volumes").and_then(Value::as_array).into_iter().flatten() {
        let whole = mount
            .pointer("/volume/subpath")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty);
        if mount.get("source").and_then(Value::as_str) == Some(SECRETS_VOLUME) && whole {
            problems.push(format!(
                "service `{name}` mounts the whole volume `{SECRETS_VOLUME}`; mount its own directory with `volume.subpath`"
            ));
        }
    }
}

/// The reader networks of the config: name and the services its
/// `ulb.bi.readers` label names.
fn reader_networks(config: &Value) -> Vec<(&str, Vec<&str>)> {
    config
        .get("networks")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(name, network)| {
            let readers = network.pointer(&format!("/labels/{READERS}"))?.as_str()?;
            Some((name.as_str(), readers.split(',').map(str::trim).collect()))
        })
        .collect()
}

/// A reader network is internal, joins one BI service and, besides it,
/// only the readers it names.
fn check_reader_networks(config: &Value, services: &[(&String, &Value)], problems: &mut Vec<String>) {
    for (network, readers) in reader_networks(config) {
        for reader in readers.iter().filter(|reader| !MAY_READ.contains(reader)) {
            problems.push(format!(
                "reader network `{network}` names `{reader}`; only {MAY_READ:?} may read gold"
            ));
        }
        if config.pointer(&format!("/networks/{network}/internal")) != Some(&Value::Bool(true)) {
            problems.push(format!("reader network `{network}` is not `internal: true`"));
        }
        let members: Vec<(&String, &Value)> = services
            .iter()
            .copied()
            .filter(|(_, service)| networks(service).contains(network))
            .collect();
        let bi = members.iter().filter(|(_, service)| is_bi(service)).count();
        if bi != 1 {
            problems.push(format!("reader network `{network}` joins {bi} BI services, not one"));
        }
        for (name, _) in members
            .iter()
            .filter(|(name, service)| !is_bi(service) && !readers.contains(&name.as_str()))
        {
            problems.push(format!(
                "service `{name}` joins reader network `{network}`, which names only {readers:?}"
            ));
        }
    }
}

/// The networks a BI service shares: only with the BI stack and proxies
/// (and a reader network with its readers), and with whom its
/// `ulb.bi.only` names.
fn check_neighbours(
    name: &str,
    service: &Value,
    services: &[(&String, &Value)],
    readers: &[(&str, Vec<&str>)],
    problems: &mut Vec<String>,
) {
    let mine = networks(service);
    for (other, peer) in services {
        let all: Vec<&str> = networks(peer).intersection(&mine).copied().collect();
        if *other != name
            && !all.is_empty()
            && let Some(only) = label(service, ONLY)
            && !only.split(',').map(str::trim).any(|allowed| allowed == other.as_str())
        {
            problems.push(format!(
                "service `{name}` (`{ONLY}: {only}`) shares network `{}` with `{other}`",
                all[0]
            ));
        }
        let shared: Vec<&str> = all
            .iter()
            .copied()
            .filter(|network| {
                !readers
                    .iter()
                    .any(|(reader, names)| reader == network && names.contains(&other.as_str()))
            })
            .collect();
        if *other == name || shared.is_empty() {
            continue;
        }
        if !is_bi(peer) && !is_proxy(peer) {
            problems.push(format!(
                "service `{name}` shares network `{}` with `{other}`, which is not part of the BI stack",
                shared[0]
            ));
        }
    }
}

/// Every finding; empty when the BI stack keeps to the rules.
#[must_use]
pub fn check(config: &Value, budget_bytes: u64, dockerfiles: &[(String, String)]) -> Vec<String> {
    let Some(services) = config.get("services").and_then(Value::as_object) else {
        return vec!["config has no `services`".to_owned()];
    };
    let mut services: Vec<(&String, &Value)> = services.iter().collect();
    services.sort_by_key(|(name, _)| name.as_str());
    let mut problems = Vec::new();
    if !services.iter().any(|(_, service)| is_bi(service)) {
        return vec![format!(
            "no service has the label `{STACK}: {BI}`; is compose.bi.yaml in the config?"
        )];
    }
    let readers = reader_networks(config);
    check_reader_networks(config, &services, &mut problems);
    let mut total = 0_u64;
    for (name, service) in services.iter().filter(|(_, service)| is_bi(service)) {
        check_replaced(name, service, &mut problems);
        check_image(name, service, dockerfiles, &mut problems);
        check_environment(name, service, &mut problems);
        check_privileges(name, service, &mut problems);
        check_secret_mounts(name, service, &mut problems);
        check_neighbours(name, service, &services, &readers, &mut problems);
        match service.pointer("/deploy/resources/limits/memory").and_then(bytes) {
            Some(limit) if limit > 0 => total = total.saturating_add(limit),
            _ => problems.push(format!("service `{name}` has no memory limit")),
        }
    }
    if total > budget_bytes {
        problems.push(format!(
            "memory limits of the BI stack add up to {total} bytes, budget {budget_bytes}; lower a limit or raise the budget with owner-review"
        ));
    }
    problems
}

/// The budget in bytes, `compose_bi_memory_limit_bytes` of `budgets.json`.
///
/// # Errors
///
/// Fails when the key is missing or not a positive whole number.
pub fn budget(budgets: &Value) -> Result<u64, String> {
    budgets
        .get("compose_bi_memory_limit_bytes")
        .and_then(Value::as_u64)
        .filter(|bytes| *bytes > 0)
        .ok_or_else(|| "budgets.json: `compose_bi_memory_limit_bytes` must be a positive whole number".to_owned())
}

#[cfg(test)]
#[path = "compose_bi_tests.rs"]
mod tests;
