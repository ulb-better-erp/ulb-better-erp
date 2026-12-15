use serde_json::{Value, json};

use super::*;

const PINNED: &str = "postgres:18-alpine@sha256:abc";
const DOCKERFILE: &str = "FROM apache/superset:6.1.0-lean@sha256:def\nUSER root\n";

fn service(networks: &[&str]) -> Value {
    let networks: serde_json::Map<String, Value> =
        networks.iter().map(|name| ((*name).to_owned(), Value::Null)).collect();
    json!({
        "image": PINNED,
        "labels": { "ulb.zone": "n", "ulb.stack": "bi" },
        "cap_drop": ["ALL"],
        "security_opt": ["no-new-privileges:true"],
        "networks": networks,
        "deploy": { "resources": { "limits": { "memory": "1073741824" } } }
    })
}

/// A trimmed config of the platform and its BI stack.
fn config() -> Value {
    let mut superset = service(&["bi", "bi-meta"]);
    superset["build"] = json!({ "context": "/repo/docker/bi", "dockerfile": "superset.Dockerfile" });
    superset["image"] = json!("ulb-superset:6.1.0");
    superset["volumes"] = json!([{ "type": "volume", "source": "bi-secrets", "target": "/run/bi-secrets", "volume": { "subpath": "superset" } }]);
    let mut superset_db = service(&["bi-meta"]);
    superset_db["labels"]["ulb.bi.only"] = json!("superset");
    let mut writer = service(&[]);
    writer["labels"]["ulb.bi.role"] = json!("secrets");
    writer["cap_add"] = json!(["CHOWN", "FOWNER"]);
    writer["volumes"] = json!([{ "type": "volume", "source": "bi-secrets", "target": "/run/bi-secrets" }]);
    json!({
        "services": {
            "db": { "image": "postgres:18-alpine", "labels": { "ulb.zone": "n" }, "networks": { "default": null } },
            "app": { "image": "ulb:local", "labels": { "ulb.zone": "n" }, "networks": { "default": null } },
            "proxy": { "image": "caddy", "labels": { "ulb.zone": "n", "ulb.role": "proxy" }, "networks": { "default": null, "bi": null } },
            "bi-secrets": writer,
            "bi-db": service(&["bi"]),
            "airflow": service(&["bi"]),
            "superset": superset,
            "superset-db": superset_db
        }
    })
}

fn dockerfiles() -> Vec<(String, String)> {
    vec![("docker/bi/superset.Dockerfile".to_owned(), DOCKERFILE.to_owned())]
}

const BUDGET: u64 = 6 * 1024 * 1024 * 1024;

fn with(change: impl FnOnce(&mut Value)) -> Vec<String> {
    let mut config = config();
    change(&mut config);
    check(&config, BUDGET, &dockerfiles())
}

// req: BI-01.1, BI-02.1, BI-04.1
#[test]
fn the_bi_stack_as_designed_passes() {
    assert_eq!(check(&config(), BUDGET, &dockerfiles()), Vec::<String>::new());
}

#[test]
fn a_config_without_the_bi_stack_fails() {
    let config = json!({ "services": { "app": { "labels": { "ulb.zone": "n" } } } });
    assert_eq!(
        check(&config, BUDGET, &[]),
        vec!["no service has the label `ulb.stack: bi`; is compose.bi.yaml in the config?"]
    );
    assert_eq!(check(&json!({}), BUDGET, &[]), vec!["config has no `services`"]);
}

#[test]
fn every_image_and_every_from_is_pinned_by_digest() {
    assert_eq!(
        with(|c| c["services"]["bi-db"]["image"] = json!("pgducklake/pgducklake:18-v1.0.2")),
        vec!["service `bi-db`: image `pgducklake/pgducklake:18-v1.0.2` is not pinned by digest"]
    );
    assert_eq!(
        with(|c| c["services"]["bi-db"]["image"] = Value::Null),
        vec!["service `bi-db` has no image"]
    );
    let unpinned = vec![(
        "docker/bi/superset.Dockerfile".to_owned(),
        "FROM --platform=linux/amd64 apache/superset:6.1.0-lean AS base\nfrom python:3@sha256:x\n".to_owned(),
    )];
    assert_eq!(
        check(&config(), BUDGET, &unpinned),
        vec![
            "service `superset`: `FROM apache/superset:6.1.0-lean` in docker/bi/superset.Dockerfile is not pinned by digest"
        ]
    );
    assert_eq!(
        check(&config(), BUDGET, &[]),
        vec!["service `superset` is built from `superset.Dockerfile`, which was not given to the check"]
    );
}

#[test]
fn a_secret_is_never_a_value() {
    for key in [
        "POSTGRES_PASSWORD",
        "SUPERSET_SECRET_KEY",
        "AIRFLOW__API_AUTH__JWT_SECRET",
        "API_TOKEN",
        "fernet_key",
    ] {
        assert_eq!(
            with(|c| c["services"]["airflow"]["environment"] = json!({ key: "hunter2" })),
            vec![format!(
                "service `airflow`: `{key}` holds a value; give secrets as a file (`_FILE`, `_CMD`)"
            )],
            "{key}"
        );
    }
    let allowed = json!({
        "POSTGRES_PASSWORD_FILE": "/run/bi-secrets/p",
        "AIRFLOW__CORE__FERNET_KEY_CMD": "cat /run/bi-secrets/fernet_key",
        "OIDC_CLIENT_SECRET": null,
        "API_TOKEN": "",
        "AIRFLOW__CORE__EXECUTOR": "LocalExecutor"
    });
    assert_eq!(
        with(|c| c["services"]["airflow"]["environment"] = allowed),
        Vec::<String>::new()
    );
}

#[test]
fn capabilities_are_dropped_and_only_file_handing_ones_added() {
    assert_eq!(
        with(|c| c["services"]["airflow"]["cap_drop"] = json!([])),
        vec!["service `airflow` does not drop all capabilities (`cap_drop: [ALL]`)"]
    );
    assert_eq!(
        with(|c| c["services"]["airflow"]["security_opt"] = json!([])),
        vec!["service `airflow` lacks `no-new-privileges:true`"]
    );
    for capability in ["NET_ADMIN", "SYS_ADMIN", "NET_RAW"] {
        assert_eq!(
            with(|c| c["services"]["bi-db"]["cap_add"] = json!([capability])),
            vec![format!("service `bi-db` adds capability `{capability}`")]
        );
    }
}

#[test]
fn the_bi_stack_never_shares_a_network_with_the_platform() {
    assert_eq!(
        with(|c| c["services"]["airflow"]["networks"]["default"] = Value::Null),
        vec![
            "service `airflow` shares network `default` with `app`, which is not part of the BI stack",
            "service `airflow` shares network `default` with `db`, which is not part of the BI stack",
        ]
    );
}

#[test]
fn a_restricted_service_meets_only_whom_it_names() {
    assert_eq!(
        with(|c| c["services"]["airflow"]["networks"]["bi-meta"] = Value::Null),
        vec!["service `superset-db` (`ulb.bi.only: superset`) shares network `bi-meta` with `airflow`"]
    );
}

#[test]
fn every_reader_mounts_only_its_own_secrets_directory() {
    for volume in [json!({}), json!({ "subpath": "" })] {
        assert_eq!(
            with(|c| c["services"]["superset"]["volumes"][0]["volume"] = volume),
            vec![
                "service `superset` mounts the whole volume `bi-secrets`; mount its own directory with `volume.subpath`"
            ]
        );
    }
}

#[test]
fn memory_is_limited_and_within_the_budget() {
    assert_eq!(
        with(|c| c["services"]["airflow"]["deploy"] = json!({})),
        vec!["service `airflow` has no memory limit"]
    );
    let config = config();
    assert_eq!(
        check(&config, 5 * 1024 * 1024 * 1024 - 1, &dockerfiles()),
        vec![
            "memory limits of the BI stack add up to 5368709120 bytes, budget 5368709119; lower a limit or raise the budget with owner-review"
        ]
    );
    assert_eq!(
        check(&config, 5 * 1024 * 1024 * 1024, &dockerfiles()),
        Vec::<String>::new()
    );
}

#[test]
fn the_budget_is_a_positive_number() {
    assert_eq!(budget(&json!({ "compose_bi_memory_limit_bytes": 42 })), Ok(42));
    for wrong in [
        json!({}),
        json!({ "compose_bi_memory_limit_bytes": 0 }),
        json!({ "compose_bi_memory_limit_bytes": "6g" }),
    ] {
        assert!(budget(&wrong).is_err(), "{wrong}");
    }
}

/// The services of the repository's BI stack, by the line that opens each.
fn repository_services() -> Vec<&'static str> {
    include_str!("../../../compose.bi.yaml")
        .lines()
        .filter_map(|line| line.strip_prefix("    ")?.strip_suffix(':'))
        .filter(|name| !name.starts_with(' ') && !name.contains(' '))
        .collect()
}

// req: BI-01.1, BI-02.1, BI-04.1
#[test]
fn the_repository_stack_runs_superset_a_ducklake_warehouse_and_airflow() {
    let text = include_str!("../../../compose.bi.yaml");
    let services = repository_services();
    for name in [
        "superset",
        "superset-db",
        "bi-db",
        "airflow-api",
        "airflow-scheduler",
        "airflow-dag-processor",
    ] {
        assert!(services.contains(&name), "{name} missing in {services:?}");
    }
    // The warehouse is pg_ducklake, pinned by digest; Superset and Airflow are pinned too.
    assert!(
        text.contains("image: &bi-db-image pgducklake/pgducklake:"),
        "the warehouse image"
    );
    assert!(
        text.contains("FROM apache/superset:") || text.contains("superset.Dockerfile"),
        "superset image"
    );
    assert!(text.contains("image: apache/airflow:"), "the airflow image");
    for line in text.lines().filter(|line| line.trim_start().starts_with("image:")) {
        let image = line.trim_start().trim_start_matches("image:").trim();
        assert!(
            image.contains("@sha256:") || !image.contains('/') || image.starts_with('*'),
            "unpinned: {line}"
        );
    }
}
