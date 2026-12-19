//! Checks of the single-host Compose setup (`okf/ops/docker.md`):
//! `cargo xtask compose-limits <config.json> [budgets.json]` on
//! `docker compose --profile demo config --format json`, and
//! `cargo xtask compose-state <ps.json>` on
//! `docker compose --profile demo ps -a --format json`; the zone check
//! `cargo xtask compose-zones` is [`zones`].

use serde_json::Value;

#[path = "compose_zones.rs"]
pub mod zones;

#[path = "compose_storage.rs"]
pub mod storage;

#[path = "compose_bi.rs"]
pub mod bi;

#[path = "compose_hardening.rs"]
pub mod hardening;

/// The memory limit budget in bytes, from `budgets.json`
/// (`compose_memory_limit_bytes`).
///
/// # Errors
///
/// Fails when the key is missing or not a positive whole number.
pub fn budget(budgets: &Value) -> Result<u64, String> {
    budgets
        .get("compose_memory_limit_bytes")
        .and_then(Value::as_u64)
        .filter(|bytes| *bytes > 0)
        .ok_or_else(|| "budgets.json: `compose_memory_limit_bytes` must be a positive whole number".to_owned())
}

fn bytes(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

/// Findings: every service needs a memory limit, and the limits together
/// stay within `budget_bytes` (DEP-07, DEP-09).
#[must_use]
pub fn check_limits(config: &Value, budget_bytes: u64) -> Vec<String> {
    let Some(services) = config.get("services").and_then(Value::as_object) else {
        return vec!["config has no `services`".to_owned()];
    };
    let mut problems = Vec::new();
    let mut total = 0_u64;
    // Sorted: serde_json keeps insertion order when another crate of the
    // workspace enables `preserve_order`, and the findings must not depend on it.
    let mut services: Vec<_> = services.iter().collect();
    services.sort_by_key(|(name, _)| name.as_str());
    for (name, service) in services {
        let limit = service.pointer("/deploy/resources/limits/memory").and_then(bytes);
        match limit {
            Some(limit) if limit > 0 => total = total.saturating_add(limit),
            _ => problems.push(format!("service `{name}` has no memory limit")),
        }
    }
    if total > budget_bytes {
        problems.push(format!(
            "memory limits add up to {total} bytes, budget {budget_bytes}; lower a limit or raise the budget with owner-review"
        ));
    }
    problems
}

/// Findings: no service runs the framework's `migrate` directly; the
/// deployment runs `migrate:safe`, which holds the migration lock and
/// refuses a database of a newer version (MIG-06, `okf/ops/migrations.md`),
/// and always with `--backup-dir`, so a checked backup comes before every
/// migration of a database with data (MIG-08, #179).
#[must_use]
pub fn check_migrate(config: &Value) -> Vec<String> {
    let Some(services) = config.get("services").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut services: Vec<_> = services.iter().collect();
    services.sort_by_key(|(name, _)| name.as_str());
    services
        .into_iter()
        .filter_map(|(name, service)| {
            let words: Vec<&str> = match service.get("command") {
                Some(Value::Array(words)) => words.iter().filter_map(Value::as_str).collect(),
                Some(Value::String(line)) => line.split_whitespace().collect(),
                _ => Vec::new(),
            };
            match words.first().copied() {
                Some("migrate:safe") if !words.contains(&"--backup-dir") => Some(format!(
                    "service `{name}` runs `migrate:safe` without `--backup-dir`; back up before migrating (MIG-08)"
                )),
                Some(word) if word == "migrate" || word.starts_with("migrate:") && word != "migrate:safe" => Some(
                    format!("service `{name}` runs `migrate` directly; run `migrate:safe` (MIG-06)"),
                ),
                _ => None,
            }
        })
        .collect()
}

/// Findings: no read-only service gets a config or secret that Compose
/// would have to write into the container (`content` or `environment`);
/// `docker compose config` accepts that, `up` refuses it after starting
/// half the services (found in the CI Compose smoke, #277). A `file` is
/// mounted and works.
#[must_use]
pub fn check_read_only_mounts(config: &Value) -> Vec<String> {
    let Some(services) = config.get("services").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut problems = Vec::new();
    for (name, service) in services {
        if service.get("read_only").and_then(Value::as_bool) != Some(true) {
            continue;
        }
        for kind in ["configs", "secrets"] {
            let used = service.get(kind).and_then(Value::as_array).into_iter().flatten();
            for source in used.filter_map(|entry| entry.get("source").and_then(Value::as_str)) {
                let definition = config.pointer(&format!("/{kind}/{source}"));
                if let Some(key) = ["content", "environment"]
                    .into_iter()
                    .find(|key| definition.and_then(|item| item.get(key)).is_some())
                {
                    problems.push(format!(
                        "read-only service `{name}` gets {kind} `{source}` from `{key}`, which Compose cannot write into it; use `file`"
                    ));
                }
            }
        }
    }
    problems.sort();
    problems
}

/// Findings on the containers after `up`: each one is running (and
/// healthy, where it has a health check) or has exited with code 0.
/// `ps` is one JSON object per line, as `docker compose ps --format json`
/// prints it.
#[must_use]
pub fn check_state(ps: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = false;
    for line in ps.lines().filter(|line| !line.trim().is_empty()) {
        let Ok(container) = serde_json::from_str::<Value>(line) else {
            problems.push(format!("not JSON: {line}"));
            continue;
        };
        seen = true;
        let text = |key: &str| container.get(key).and_then(Value::as_str).unwrap_or_default();
        let service = text("Service");
        let (state, health) = (text("State"), text("Health"));
        let exit = container.get("ExitCode").and_then(Value::as_i64);
        match (state, health, exit) {
            ("running", "" | "healthy", _) | ("exited", _, Some(0)) => {}
            _ => problems.push(format!(
                "`{service}`: state {state}, health `{health}`, exit code {}",
                exit.map_or_else(|| "none".to_owned(), |code| code.to_string())
            )),
        }
    }
    if !seen {
        problems.push("no containers".to_owned());
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_only_services_take_configs_and_secrets_only_from_files() {
        let config = json!({
            "services": {
                "proxy": { "read_only": true, "configs": [{ "source": "inline", "target": "/c" }, { "source": "mounted" }] },
                "app": { "read_only": true, "secrets": [{ "source": "token" }] },
                "writable": { "configs": [{ "source": "inline" }] }
            },
            "configs": { "inline": { "content": "x" }, "mounted": { "file": "./x" } },
            "secrets": { "token": { "environment": "TOKEN" } }
        });
        assert_eq!(
            check_read_only_mounts(&config),
            vec![
                "read-only service `app` gets secrets `token` from `environment`, which Compose cannot write into it; use `file`",
                "read-only service `proxy` gets configs `inline` from `content`, which Compose cannot write into it; use `file`",
            ]
        );
        assert_eq!(check_read_only_mounts(&json!({})), Vec::<String>::new());
    }

    #[test]
    fn only_migrate_safe_may_migrate() {
        let config = serde_json::json!({ "services": {
            "a": { "command": ["migrate", "--force"] },
            "b": { "command": "migrate:fresh --seed" },
            "c": { "command": ["migrate:safe", "--backup-dir", "/app/storage/backups"] },
            "d": { "command": ["serve"] },
            "e": {},
            "f": { "command": "migrate:safe --backup-dir /b" },
            "g": { "command": 3 },
            "h": { "command": ["migrate:safe"] },
            "i": { "command": "migrate:safe --runtime-login ulb_app" },
        }});
        assert_eq!(
            check_migrate(&config),
            vec![
                "service `a` runs `migrate` directly; run `migrate:safe` (MIG-06)",
                "service `b` runs `migrate` directly; run `migrate:safe` (MIG-06)",
                "service `h` runs `migrate:safe` without `--backup-dir`; back up before migrating (MIG-08)",
                "service `i` runs `migrate:safe` without `--backup-dir`; back up before migrating (MIG-08)",
            ]
        );
        assert_eq!(check_migrate(&serde_json::json!({})), Vec::<String>::new());
    }
    use serde_json::json;

    fn config() -> Value {
        json!({ "services": {
            "app": { "deploy": { "resources": { "limits": { "memory": "536870912" } } } },
            "db": { "deploy": { "resources": { "limits": { "memory": 1_073_741_824_u64 } } } }
        }})
    }

    #[test]
    fn limits_at_the_budget_pass() {
        assert_eq!(check_limits(&config(), 1_610_612_736), Vec::<String>::new());
    }

    #[test]
    fn limits_over_the_budget_fail() {
        let problems = check_limits(&config(), 1_610_612_735);
        assert_eq!(problems.len(), 1);
        assert!(
            problems[0].starts_with("memory limits add up to 1610612736 bytes"),
            "{problems:?}"
        );
    }

    #[test]
    fn a_service_without_limit_fails() {
        let mut config = config();
        config["services"]["worker"] = json!({});
        config["services"]["seed"] = json!({ "deploy": { "resources": { "limits": { "memory": "0" } } } });
        let problems = check_limits(&config, u64::MAX);
        assert_eq!(
            problems,
            vec![
                "service `seed` has no memory limit".to_owned(),
                "service `worker` has no memory limit".to_owned()
            ]
        );
    }

    #[test]
    fn config_without_services_fails() {
        assert_eq!(check_limits(&json!({}), 1), vec!["config has no `services`".to_owned()]);
    }

    #[test]
    fn budget_needs_a_positive_number() {
        assert_eq!(budget(&json!({ "compose_memory_limit_bytes": 9 })), Ok(9));
        for bad in [json!({}), json!({ "compose_memory_limit_bytes": 0 })] {
            assert!(budget(&bad).is_err(), "{bad}");
        }
    }

    const GOOD: &str = r#"{"Service":"app","State":"running","Health":"healthy","ExitCode":0}
{"Service":"worker","State":"running","Health":"","ExitCode":0}
{"Service":"seed","State":"exited","Health":"","ExitCode":0}
"#;

    #[test]
    fn running_healthy_and_finished_containers_pass() {
        assert_eq!(check_state(GOOD), Vec::<String>::new());
    }

    #[test]
    fn failed_unhealthy_or_starting_containers_fail() {
        for (line, expected) in [
            (
                r#"{"Service":"seed","State":"exited","Health":"","ExitCode":1}"#,
                "`seed`: state exited, health ``, exit code 1",
            ),
            (
                r#"{"Service":"app","State":"running","Health":"unhealthy","ExitCode":0}"#,
                "`app`: state running, health `unhealthy`, exit code 0",
            ),
            (
                r#"{"Service":"app","State":"running","Health":"starting","ExitCode":0}"#,
                "`app`: state running, health `starting`, exit code 0",
            ),
            (
                r#"{"Service":"db","State":"restarting","Health":""}"#,
                "`db`: state restarting, health ``, exit code none",
            ),
        ] {
            assert_eq!(check_state(line), vec![expected.to_owned()]);
        }
    }

    #[test]
    fn no_containers_or_garbage_fails() {
        assert_eq!(check_state("\n"), vec!["no containers".to_owned()]);
        assert_eq!(
            check_state("oops"),
            vec!["not JSON: oops".to_owned(), "no containers".to_owned()]
        );
    }
}
