use serde_json::{Value, json};

use super::*;

const PINNED: &str = "postgres:18-alpine@sha256:abc";
const DOCKERFILE: &str = "FROM example/tool:1.0@sha256:def\nUSER root\n";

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
    let mut tool = service(&["bi", "tool-meta"]);
    tool["build"] = json!({ "context": "/repo/docker/bi", "dockerfile": "tool.Dockerfile" });
    tool["image"] = json!("ulb-tool:1.0");
    tool["volumes"] = json!([{ "type": "volume", "source": "bi-secrets", "target": "/run/bi-secrets", "volume": { "subpath": "tool" } }]);
    let mut tool_db = service(&["tool-meta"]);
    tool_db["labels"]["ulb.bi.only"] = json!("tool");
    let mut writer = service(&[]);
    writer["labels"]["ulb.bi.role"] = json!("secrets");
    writer["cap_add"] = json!(["CHOWN", "FOWNER"]);
    writer["volumes"] = json!([{ "type": "volume", "source": "bi-secrets", "target": "/run/bi-secrets" }]);
    let mut warehouse = service(&["bi", "bi-gold"]);
    warehouse["labels"]["ulb.bi.role"] = json!("warehouse");
    warehouse["volumes"] = json!([
        { "type": "volume", "source": "bi-secrets", "target": "/run/bi-secrets", "volume": { "subpath": "bi-db" } },
        { "type": "volume", "source": "bi-db", "target": "/var/lib/postgresql" }
    ]);
    json!({
        "services": {
            "db": { "image": "postgres:18-alpine", "labels": { "ulb.zone": "n" }, "networks": { "default": null } },
            "app": { "image": "ulb:local", "labels": { "ulb.zone": "n" }, "networks": { "default": null, "bi-gold": null } },
            "proxy": { "image": "caddy", "labels": { "ulb.zone": "n", "ulb.role": "proxy" }, "networks": { "default": null, "bi": null } },
            "bi-secrets": writer,
            "bi-db": warehouse,
            "airflow": service(&["bi"]),
            "tool": tool,
            "tool-db": tool_db
        },
        "networks": {
            "bi-gold": { "internal": true, "labels": { "ulb.bi.readers": "app" } }
        }
    })
}

fn dockerfiles() -> Vec<(String, String)> {
    vec![("docker/bi/tool.Dockerfile".to_owned(), DOCKERFILE.to_owned())]
}

const BUDGET: u64 = 6 * 1024 * 1024 * 1024;

fn with(change: impl FnOnce(&mut Value)) -> Vec<String> {
    let mut config = config();
    change(&mut config);
    check(&config, BUDGET, &dockerfiles())
}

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
        "docker/bi/tool.Dockerfile".to_owned(),
        "FROM --platform=linux/amd64 example/tool:1.0 AS base\nfrom python:3@sha256:x\n".to_owned(),
    )];
    assert_eq!(
        check(&config(), BUDGET, &unpinned),
        vec!["service `tool`: `FROM example/tool:1.0` in docker/bi/tool.Dockerfile is not pinned by digest"]
    );
    assert_eq!(
        check(&config(), BUDGET, &[]),
        vec!["service `tool` is built from `tool.Dockerfile`, which was not given to the check"]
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
fn a_reader_network_is_internal_with_one_bi_service_and_its_readers() {
    assert_eq!(
        with(|c| c["networks"]["bi-gold"]["internal"] = json!(false)),
        vec!["reader network `bi-gold` is not `internal: true`"]
    );
    assert_eq!(
        with(|c| c["services"]["airflow"]["networks"]["bi-gold"] = Value::Null),
        vec!["reader network `bi-gold` joins 2 BI services, not one"]
    );
    assert_eq!(
        with(|c| c["services"]["bi-db"]["networks"] = json!({ "bi": null })),
        vec!["reader network `bi-gold` joins 0 BI services, not one"]
    );
    assert_eq!(
        with(|c| c["services"]["db"]["networks"]["bi-gold"] = Value::Null),
        vec![
            "service `db` joins reader network `bi-gold`, which names only [\"app\"]",
            "service `bi-db` shares network `bi-gold` with `db`, which is not part of the BI stack",
        ]
    );
    for named in ["app,db", "app,airflow", "app,"] {
        let reader = named.split(',').nth(1).unwrap();
        assert_eq!(
            with(|c| c["networks"]["bi-gold"]["labels"]["ulb.bi.readers"] = json!(named)),
            vec![format!(
                "reader network `bi-gold` names `{reader}`; only [\"app\"] may read gold"
            )]
        );
    }
    let mut both = with(|c| {
        c["networks"]["bi-gold"]["labels"]["ulb.bi.readers"] = json!("app,db");
        c["services"]["db"]["networks"]["bi-gold"] = Value::Null;
    });
    both.sort();
    assert_eq!(
        both,
        vec!["reader network `bi-gold` names `db`; only [\"app\"] may read gold"]
    );
    assert_eq!(
        with(|c| c["networks"]["bi-gold"]["labels"] = json!({})),
        vec!["service `bi-db` shares network `bi-gold` with `app`, which is not part of the BI stack"]
    );
}

#[test]
fn a_restricted_service_meets_only_whom_it_names() {
    assert_eq!(
        with(|c| c["services"]["airflow"]["networks"]["tool-meta"] = Value::Null),
        vec!["service `tool-db` (`ulb.bi.only: tool`) shares network `tool-meta` with `airflow`"]
    );
}

#[test]
fn every_reader_mounts_only_its_own_secrets_directory() {
    for volume in [json!({}), json!({ "subpath": "" })] {
        assert_eq!(
            with(|c| c["services"]["tool"]["volumes"][0]["volume"] = volume),
            vec!["service `tool` mounts the whole volume `bi-secrets`; mount its own directory with `volume.subpath`"]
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

#[test]
fn the_repository_stack_runs_a_ducklake_warehouse_and_airflow_and_no_superset() {
    let text = include_str!("../../../compose.bi.yaml");
    let services = repository_services();
    for name in ["bi-db", "airflow-api", "airflow-scheduler", "airflow-dag-processor"] {
        assert!(services.contains(&name), "{name} missing in {services:?}");
    }
    assert!(
        text.lines()
            .filter(|line| line.to_lowercase().contains("superset"))
            .all(|line| line.trim_start().starts_with('#')),
        "Superset was replaced by native dashboards (#377)"
    );
    // The warehouse is pg_ducklake, pinned by digest; Airflow is pinned too.
    assert!(text.contains("pgducklake/pgducklake:18"), "the warehouse image");
    assert!(text.contains("/apache/airflow:"), "the airflow image");
    for line in text.lines().filter(|line| line.trim_start().starts_with("image:")) {
        let image = line.trim_start().trim_start_matches("image:").trim();
        assert!(
            image.contains("@sha256:") || !image.contains('/') || image.starts_with('*'),
            "unpinned: {line}"
        );
    }
}

#[test]
fn a_replaced_component_cannot_come_back() {
    for (name, image) in [
        ("superset", "apache/superset:6.1.0@sha256:abc"),
        ("dash", "ghcr.io/example/Superset-lean@sha256:abc"),
    ] {
        let found = with(|c| {
            c["services"][name] = service(&["bi"]);
            c["services"][name]["image"] = json!(image);
        });
        assert_eq!(
            found,
            vec![format!(
                "service `{name}` runs `superset`, which was replaced: native dashboards since 2026-12-16 (#377)"
            )],
            "{name}"
        );
    }
    // Built from a Dockerfile that names it.
    let found = with(|c| c["services"]["tool"]["build"]["dockerfile"] = json!("superset.Dockerfile"));
    assert!(
        found
            .iter()
            .any(|problem| problem.contains("runs `superset`, which was replaced")),
        "{found:?}"
    );
}

/// #1048: the BI service of a reader network is the warehouse by what it
/// is, not any single BI service. Whichever BI service takes the
/// warehouse's place on the network, with or without its label, is
/// refused; so is a second warehouse and one without the data.
#[test]
fn only_the_warehouse_joins_a_reader_network() {
    let others: Vec<String> = config()["services"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(name, service)| service["labels"]["ulb.stack"] == "bi" && *name != "bi-db")
        .map(|(name, _)| name.clone())
        .collect();
    assert!(others.len() >= 4, "{others:?}");
    for other in &others {
        // The other service instead of the warehouse.
        let moved = with(|c| {
            c["services"]["bi-db"]["networks"] = json!({ "bi": null });
            c["services"][other]["networks"]["bi-gold"] = Value::Null;
        });
        assert!(
            moved.contains(&format!(
                "reader network `bi-gold` joins `{other}`, which is not the warehouse (`ulb.bi.role: warehouse`)"
            )),
            "{other}: {moved:?}"
        );
        // The same with the label moved along: the data stays where it is.
        let relabelled = with(|c| {
            c["services"]["bi-db"]["networks"] = json!({ "bi": null });
            c["services"]["bi-db"]["labels"]["ulb.bi.role"] = Value::Null;
            c["services"][other]["networks"]["bi-gold"] = Value::Null;
            c["services"][other]["labels"]["ulb.bi.role"] = json!("warehouse");
        });
        assert!(
            relabelled.contains(&format!(
                "service `{other}` is labelled `ulb.bi.role: warehouse` but does not mount the volume `bi-db` at `/var/lib/postgresql`"
            )) && relabelled.contains(
                &"service `bi-db` mounts the warehouse's volume `bi-db` without being the warehouse".to_owned()
            ),
            "{other}: {relabelled:?}"
        );
        // A second service that calls itself the warehouse, with the data.
        let second = with(|c| {
            c["services"][other]["labels"]["ulb.bi.role"] = json!("warehouse");
            c["services"][other]["volumes"] = c["services"]["bi-db"]["volumes"].clone();
        });
        assert!(
            second.contains(&"2 services are labelled `ulb.bi.role: warehouse`, at most one may be".to_owned()),
            "{other}: {second:?}"
        );
    }
    assert_eq!(
        with(|c| c["services"]["bi-db"]["labels"]["ulb.bi.role"] = Value::Null),
        vec![
            "service `bi-db` mounts the warehouse's volume `bi-db` without being the warehouse",
            "service `bi-db` mounts the warehouse's secrets `bi-db` without being the warehouse",
            "reader network `bi-gold` joins `bi-db`, which is not the warehouse (`ulb.bi.role: warehouse`)",
        ]
    );
}

fn data_mount() -> Value {
    json!({ "type": "volume", "source": "bi-db", "target": "/var/lib/postgresql" })
}

fn secrets_mount(subpath: &str) -> Value {
    json!({ "type": "volume", "source": "bi-secrets", "target": "/run/bi-secrets", "volume": { "subpath": subpath } })
}

fn refused(problems: &[String], part: &str) {
    assert!(
        problems.iter().any(|problem| problem.contains(part)),
        "{part}: {problems:?}"
    );
}

/// The warehouse is the warehouse by what it holds: the label on a
/// service that got the data volume's key, a renamed or foreign volume or
/// other secrets is refused.
#[test]
fn the_warehouse_role_follows_the_data_and_the_secrets() {
    // The real data under another key, the key's volume mounted aside by
    // the service that took the label and the network.
    let renamed = with(|c| {
        c["services"]["bi-db"]["networks"] = json!({ "bi": null });
        c["services"]["bi-db"]["labels"]["ulb.bi.role"] = Value::Null;
        c["services"]["bi-db"]["volumes"][1]["source"] = json!("bi-data");
        c["services"]["airflow"]["networks"]["bi-gold"] = Value::Null;
        c["services"]["airflow"]["labels"]["ulb.bi.role"] = json!("warehouse");
        c["services"]["airflow"]["volumes"] = json!([
            { "type": "volume", "source": "bi-db", "target": "/mnt/unused" },
            secrets_mount("airflow")
        ]);
    });
    refused(
        &renamed,
        "service `airflow` is labelled `ulb.bi.role: warehouse` but does not mount the volume `bi-db` at",
    );
    refused(
        &renamed,
        "service `airflow` is labelled `ulb.bi.role: warehouse` but mounts the secrets [\"airflow\"]",
    );
    refused(
        &renamed,
        "service `bi-db` mounts the warehouse's secrets `bi-db` without being the warehouse",
    );
    // The data where the server keeps it, but Airflow's secrets beside the
    // warehouse's.
    let both = with(|c| {
        c["services"]["bi-db"]["volumes"]
            .as_array_mut()
            .unwrap()
            .push(secrets_mount("airflow"));
    });
    assert_eq!(
        both,
        vec![
            "service `bi-db` is labelled `ulb.bi.role: warehouse` but mounts the secrets [\"bi-db\", \"airflow\"], not only `bi-db`"
        ]
    );
    // The key names another volume, or one from outside.
    for volume in [
        json!({ "name": "ulb_decoy" }),
        json!({ "name": "ulb_bi-db", "external": true }),
    ] {
        let foreign = with(|c| c["volumes"] = json!({ "bi-db": volume }));
        refused(&foreign, "the volume `bi-db` is another one");
    }
    // The rendered name with the project in front is the volume itself.
    assert_eq!(
        with(|c| c["volumes"] = json!({ "bi-db": { "name": "ulb_bi-db" } })),
        Vec::<String>::new()
    );
}

/// Nobody else has the warehouse's data, its secrets, its volumes or its
/// role, in the BI stack or not, under whichever key.
#[test]
fn nobody_else_holds_what_makes_the_warehouse() {
    for other in ["airflow", "tool", "app", "db"] {
        let with_data = with(|c| c["services"][other]["volumes"] = json!([data_mount()]));
        refused(
            &with_data,
            &format!("service `{other}` mounts the warehouse's volume `bi-db` without being the warehouse"),
        );
        let with_secrets = with(|c| c["services"][other]["volumes"] = json!([secrets_mount("bi-db")]));
        refused(
            &with_secrets,
            &format!("service `{other}` mounts the warehouse's secrets `bi-db` without being the warehouse"),
        );
        let labelled = with(|c| c["services"][other]["labels"]["ulb.bi.role"] = json!("warehouse"));
        refused(
            &labelled,
            "2 services are labelled `ulb.bi.role: warehouse`, at most one may be",
        );
        for from in ["bi-db", "bi-db:ro"] {
            let taken = with(|c| c["services"][other]["volumes_from"] = json!([from]));
            refused(
                &taken,
                &format!("service `{other}` takes the volumes of the warehouse `bi-db` (`volumes_from`)"),
            );
        }
    }
    // A second key for the same volume.
    let aliased = with(|c| {
        c["volumes"] = json!({ "bi-db": { "name": "ulb_bi-db" }, "copy": { "name": "ulb_bi-db" } });
        c["services"]["airflow"]["volumes"] = json!([{ "type": "volume", "source": "copy", "target": "/mnt/copy" }]);
    });
    assert_eq!(
        aliased,
        vec!["service `airflow` mounts the warehouse's volume `bi-db` without being the warehouse"]
    );
    // The volumes of a service that is not the warehouse are not this rule's.
    assert_eq!(
        with(|c| c["services"]["tool"]["volumes_from"] = json!(["airflow"])),
        Vec::<String>::new()
    );
}
