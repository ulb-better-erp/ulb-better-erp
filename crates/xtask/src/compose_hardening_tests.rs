use serde_json::{Value, json};

use super::*;

const PROJECT: &str = "/repo";

/// A hardened service as `docker compose config` renders it.
fn service() -> Value {
    json!({
        "image": "ulb-better-erp:local",
        "cap_drop": ["ALL"],
        "security_opt": ["no-new-privileges:true"],
        "labels": { "ulb.zone": "n" },
        "networks": { "default": null }
    })
}

fn volume(source: &str, target: &str, read_only: bool) -> Value {
    json!({ "type": "volume", "source": source, "target": target, "read_only": read_only, "volume": {} })
}

fn bind(source: &str, target: &str) -> Value {
    json!({ "type": "bind", "source": source, "target": target, "read_only": true, "bind": {} })
}

/// The production proxy, with its binds.
fn proxy() -> Value {
    let mut proxy = service();
    proxy["user"] = json!("65532:65532");
    proxy["configs"] = json!([{ "source": "proxy-n", "target": "/etc/caddy/Caddyfile" }]);
    proxy["volumes"] = json!([
        bind("/repo/deploy/Caddyfile", "/etc/caddy/Caddyfile"),
        bind("/repo/deploy/tls", "/run/ulb-tls"),
        volume("caddy-data", "/data", false),
    ]);
    proxy
}

/// The services of the platform, the BI stack and production, with every
/// allowed bind, as `docker compose config` renders them.
fn services() -> Value {
    let mut app = service();
    app["volumes"] = json!([
        volume("secrets", "/run/ulb-secrets", true),
        volume("storage", "/app/storage/app", false),
        bind("/repo/deploy/legal", "/run/ulb-legal"),
    ]);
    let mut db = service();
    db["image"] = json!("postgres:18-alpine@sha256:abc");
    db["cap_add"] = json!(["CHOWN", "DAC_OVERRIDE", "FOWNER", "SETGID", "SETUID"]);
    db["volumes"] = json!([
        volume("secrets", "/run/ulb-secrets", true),
        volume("db", "/var/lib/postgresql", false)
    ]);
    let mut bi_db = db.clone();
    bi_db["volumes"] = json!([
        { "type": "volume", "source": "bi-secrets", "target": "/run/bi-secrets", "read_only": true, "volume": { "subpath": "bi-db" } },
        bind("/repo/docker/bi/initdb.sh", "/docker-entrypoint-initdb.d/0100-ulb-bi.sh"),
        volume("bi-db", "/var/lib/postgresql", false),
    ]);
    let mut bi_secrets = service();
    bi_secrets["cap_add"] = json!(["CHOWN", "DAC_OVERRIDE", "FOWNER"]);
    bi_secrets["network_mode"] = json!("none");
    bi_secrets["user"] = json!("0:0");
    bi_secrets["volumes"] = json!([
        volume("bi-secrets", "/run/bi-secrets", false),
        bind("/repo/docker/bi/secrets.sh", "/bi/secrets.sh"),
    ]);
    let mut airflow = service();
    airflow["build"] = json!({ "context": "/repo/docker/bi", "dockerfile": "airflow.Dockerfile" });
    airflow["volumes"] = json!([bind("/repo/bi/dags", "/opt/airflow/dags")]);
    let mut redis = service();
    redis["user"] = json!("999:1000");
    let mut secrets = service();
    secrets["network_mode"] = json!("none");
    secrets["volumes"] = json!([volume("secrets", "/run/ulb-secrets", false)]);
    json!({
        "airflow": airflow,
        "app": app,
        "bi-db": bi_db,
        "bi-secrets": bi_secrets,
        "db": db,
        "proxy": proxy(),
        "redis": redis,
        "secrets": secrets
    })
}

/// A trimmed render of compose.yaml with every overlay, modelled on
/// `docker compose ... --profile '*' config --format json`.
fn config() -> Value {
    json!({
        "name": "ulb",
        "services": services(),
        "configs": {
            "inline": { "name": "ulb_inline", "content": "x" },
            "proxy-bi": { "name": "ulb_proxy-bi", "file": "/repo/docker/bi/proxy-bi.Caddyfile" },
            "proxy-n": { "name": "ulb_proxy-n", "file": "/repo/docker/proxy-n.Caddyfile" },
            "proxy-n-keycloak": { "name": "ulb_proxy-n", "file": "/repo/docker/keycloak/proxy-n.Caddyfile" }
        },
        "secrets": {
            "app_key": { "name": "ulb_app_key", "environment": "APP_KEY" },
            "metrics_token": { "name": "ulb_metrics_token", "file": "/repo/deploy/secrets/metrics_token" },
            "n_api_token": { "name": "ulb_n_api_token", "file": "/repo/storage/app/zone-n-api-token" },
            "oidc_client_secret": { "name": "ulb_oidc_client_secret", "file": "/repo/deploy/secrets/oidc_client_secret" }
        },
        "volumes": {
            "bi-db": { "name": "ulb_bi-db", "labels": { "ulb.zone": "n" } },
            "bi-secrets": { "name": "ulb_bi-secrets", "labels": { "ulb.zone": "n" } },
            "caddy-data": { "name": "ulb_caddy-data", "driver": "local" },
            "db": { "name": "ulb_db", "labels": { "ulb.zone": "n" } },
            "secrets": { "name": "ulb_secrets", "labels": { "ulb.zone": "n" } },
            "storage": { "name": "ulb_storage", "labels": { "ulb.zone": "n" } }
        }
    })
}

fn with(change: impl FnOnce(&mut Value)) -> Vec<String> {
    let mut config = config();
    change(&mut config);
    check(&config, PROJECT)
}

/// The findings when the service `app` gets `field: value`.
fn app_with(field: &str, value: Value) -> Vec<String> {
    with(|c| c["services"]["app"][field] = value)
}

/// The findings when the service `app` lacks `field`.
fn app_without(field: &str) -> Vec<String> {
    with(|c| {
        c["services"]["app"].as_object_mut().expect("app").remove(field);
    })
}

/// The findings when the service `app` mounts `mount` in addition.
fn app_mounting(mount: Value) -> Vec<String> {
    with(|c| {
        c["services"]["app"]["volumes"]
            .as_array_mut()
            .expect("volumes")
            .push(mount);
    })
}

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn the_platform_as_rendered_passes() {
    assert_eq!(check(&config(), PROJECT), none());
}

#[test]
fn a_config_without_services_fails() {
    assert_eq!(check(&json!({}), PROJECT), vec!["config has no `services`"]);
    assert_eq!(
        check(&json!({ "services": [] }), PROJECT),
        vec!["config has no `services`"]
    );
}

#[test]
fn no_service_is_privileged() {
    assert_eq!(app_with("privileged", json!(true)), vec!["service `app` is privileged"]);
    assert_eq!(app_with("privileged", json!(false)), none());
}

#[test]
fn every_service_drops_all_capabilities() {
    let missing = vec!["service `app` does not drop all capabilities (`cap_drop: [ALL]`)"];
    assert_eq!(app_without("cap_drop"), missing);
    assert_eq!(app_with("cap_drop", json!([])), missing);
    assert_eq!(app_with("cap_drop", json!(["NET_RAW", "SYS_ADMIN"])), missing);
    assert_eq!(app_with("cap_drop", json!(["NET_RAW", "ALL"])), none());
}

#[test]
fn every_service_has_no_new_privileges() {
    let missing = vec!["service `app` lacks `no-new-privileges:true`"];
    assert_eq!(app_without("security_opt"), missing);
    assert_eq!(app_with("security_opt", json!([])), missing);
    assert_eq!(app_with("security_opt", json!(["no-new-privileges:false"])), missing);
    assert_eq!(
        app_with(
            "security_opt",
            json!(["label=type:svirt_lxc_net_t", "no-new-privileges:true"])
        ),
        none()
    );
}

#[test]
fn only_file_handing_capabilities_may_be_added() {
    assert_eq!(
        app_with("cap_add", json!(["CHOWN", "SYS_ADMIN", "NET_ADMIN"])),
        vec![
            "service `app` adds capability `SYS_ADMIN`",
            "service `app` adds capability `NET_ADMIN`"
        ]
    );
    // A `CAP_` prefix names the same capability: it neither hides a
    // forbidden one nor turns an allowed one into a finding.
    assert_eq!(
        app_with("cap_add", json!(["CAP_SYS_ADMIN"])),
        vec!["service `app` adds capability `CAP_SYS_ADMIN`"]
    );
    assert_eq!(
        app_with("cap_add", json!(["CAP_CHOWN", "CAP_SETUID", "SETGID"])),
        none()
    );
    assert_eq!(app_with("cap_add", json!(CAPABILITIES)), none());
    assert_eq!(
        app_with("cap_add", json!(["ALL"])),
        vec!["service `app` adds capability `ALL`"]
    );
}

#[test]
fn no_service_shares_a_host_namespace() {
    for key in ["pid", "ipc", "uts", "userns_mode", "cgroup", "network_mode"] {
        assert_eq!(
            app_with(key, json!("host")),
            vec![format!(
                "service `app` shares the host's `{key}` namespace (`{key}: host`)"
            )],
            "{key}"
        );
    }
    assert_eq!(app_with("network_mode", json!("none")), none());
    assert_eq!(app_with("network_mode", json!("service:proxy")), none());
    assert_eq!(app_with("ipc", json!("private")), none());
    assert_eq!(app_with("cgroup", json!("private")), none());
}

#[test]
fn no_service_maps_host_devices() {
    assert_eq!(
        app_with(
            "devices",
            json!([{ "source": "/dev/sda", "target": "/dev/sda", "permissions": "rwm" }])
        ),
        vec!["service `app` maps host devices (`devices`)"]
    );
    assert_eq!(
        app_with("device_cgroup_rules", json!(["c 1:3 mr"])),
        vec!["service `app` maps host devices (`device_cgroup_rules`)"]
    );
    assert_eq!(app_with("devices", json!([])), none());
    assert_eq!(app_with("device_cgroup_rules", json!([])), none());
}

#[test]
fn no_service_turns_confinement_off() {
    for entry in [
        "seccomp=unconfined",
        "seccomp:unconfined",
        "apparmor=unconfined",
        "apparmor:unconfined",
        "label:disable",
        "label=disable",
    ] {
        assert_eq!(
            app_with("security_opt", json!(["no-new-privileges:true", entry])),
            vec![format!("service `app` turns off confinement (`{entry}`)")],
            "{entry}"
        );
    }
    for entry in [
        "seccomp=/etc/docker/seccomp.json",
        "apparmor=docker-default",
        "label=level:s0:c100,c200",
    ] {
        assert_eq!(
            app_with("security_opt", json!(["no-new-privileges:true", entry])),
            none(),
            "{entry}"
        );
    }
}

#[test]
fn no_service_builds_with_privileges() {
    let privileged = vec!["service `airflow` builds with privileges"];
    assert_eq!(
        with(|c| c["services"]["airflow"]["build"]["privileged"] = json!(true)),
        privileged
    );
    assert_eq!(
        with(|c| c["services"]["airflow"]["build"]["entitlements"] = json!(["security.insecure"])),
        privileged
    );
    assert_eq!(
        with(|c| c["services"]["airflow"]["build"]["entitlements"] = json!(["network.host"])),
        privileged
    );
    assert_eq!(
        with(|c| c["services"]["airflow"]["build"]["privileged"] = json!(false)),
        none()
    );
    assert_eq!(
        with(|c| c["services"]["airflow"]["build"]["entitlements"] = json!([])),
        none()
    );
}

#[test]
fn the_docker_socket_is_never_mounted_and_reported_once() {
    for source in ["/var/run/docker.sock", "/run/docker.sock"] {
        let expected = vec![format!("service `app` mounts the Docker socket (`{source}`)")];
        // Read-only or writable, outside the allow-list: one finding.
        assert_eq!(app_mounting(bind(source, "/var/run/docker.sock")), expected, "{source}");
        let mut writable = bind(source, "/var/run/docker.sock");
        writable["read_only"] = json!(false);
        assert_eq!(app_mounting(writable), expected, "{source} writable");
    }
    // A socket reached through the target, whatever the source is called.
    assert_eq!(
        app_mounting(volume("dind", "/var/run/docker.sock", true)),
        vec!["service `app` mounts the Docker socket (`dind`)"]
    );
}

#[test]
fn every_bind_mount_is_read_only() {
    let mut writable = bind("/repo/bi/dags", "/opt/airflow/dags");
    writable["read_only"] = json!(false);
    assert_eq!(
        app_mounting(writable),
        vec!["service `app` mounts `bi/dags` writable from the host"]
    );
    let mut unset = bind("/repo/deploy/tls", "/run/ulb-tls");
    unset.as_object_mut().unwrap().remove("read_only");
    assert_eq!(
        app_mounting(unset),
        vec!["service `app` mounts `deploy/tls` writable from the host"]
    );
    // Outside the project: the path as given, and not in the allow-list.
    let mut outside = bind("/etc", "/host-etc");
    outside["read_only"] = json!(false);
    assert_eq!(
        app_mounting(outside),
        vec![
            "service `app` mounts `/etc` writable from the host",
            "service `app` mounts host path `/etc`, which is not in the bind allow-list",
        ]
    );
    // A named volume may be writable; it is not the host's.
    assert_eq!(app_mounting(volume("storage", "/elsewhere", false)), none());
}

#[test]
fn bind_sources_come_from_the_allow_list() {
    let refused = |source: &str| {
        vec![format!(
            "service `app` mounts host path `{source}`, which is not in the bind allow-list"
        )]
    };
    for source in [
        "/",
        "/etc",
        "/repo",
        "/repo/",
        "/repo/deploy",
        "/repo/deploy/secrets",
        "/repo/deploy/secrets/other",
        "/repo/bi/dagsX",
        "/repo/bi/dags.bak",
        "/repo/deploy/Caddyfile2",
        "/repo/bi/dags/../../../etc",
        "/repo/bi/dags/..",
        "/repo/../repo/bi/dags",
        "bi/dags",
        "./bi/dags",
        "/other/bi/dags",
        "/repository/bi/dags",
        "",
    ] {
        assert_eq!(app_mounting(bind(source, "/mnt")), refused(source), "{source:?}");
    }
    for source in [
        "/repo/bi/dags",
        "/repo/bi/dags/pipelines",
        "/repo/deploy/tls/cert.pem",
        "/repo/deploy/legal",
    ] {
        assert_eq!(app_mounting(bind(source, "/mnt")), none(), "{source}");
    }
}

#[test]
fn the_allow_list_holds_plain_relative_paths_that_each_pass() {
    for entry in BINDS {
        assert!(
            !entry.is_empty() && !entry.starts_with('/') && !entry.ends_with('/'),
            "{entry}"
        );
        assert!(
            entry
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != ".."),
            "{entry}"
        );
        assert_eq!(
            app_mounting(bind(&format!("{PROJECT}/{entry}"), "/mnt")),
            none(),
            "{entry}"
        );
    }
    let mut sorted = BINDS.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), BINDS.len(), "no entry twice");
}

#[test]
fn a_trailing_slash_on_the_project_dir_is_tolerated() {
    assert_eq!(check(&config(), "/repo/"), none());
    let mut config = config();
    let mut writable = bind("/repo/bi/dags", "/opt/airflow/dags");
    writable["read_only"] = json!(false);
    config["services"]["app"]["volumes"]
        .as_array_mut()
        .unwrap()
        .push(writable);
    config["services"]["app"]["volumes"]
        .as_array_mut()
        .unwrap()
        .push(bind("/repo/bi/dagsX", "/mnt"));
    let expected = vec![
        "service `app` mounts `bi/dags` writable from the host",
        "service `app` mounts host path `/repo/bi/dagsX`, which is not in the bind allow-list",
    ];
    assert_eq!(check(&config, "/repo/"), expected);
    assert_eq!(check(&config, "/repo"), expected);
}

#[test]
fn configs_and_secrets_read_only_allowed_files() {
    assert_eq!(
        with(|c| c["configs"]["proxy-n"]["file"] = json!("/etc/passwd")),
        vec!["config `proxy-n` reads host file `/etc/passwd`, which is not in the bind allow-list"]
    );
    assert_eq!(
        with(|c| c["secrets"]["metrics_token"]["file"] = json!("/repo/deploy/secrets")),
        vec!["secret `metrics_token` reads host file `/repo/deploy/secrets`, which is not in the bind allow-list"]
    );
    assert_eq!(
        with(|c| c["secrets"]["stolen"] = json!({ "file": "/repo/deploy/secrets/metrics_token/../../../.env" })),
        vec![
            "secret `stolen` reads host file `/repo/deploy/secrets/metrics_token/../../../.env`, which is not in the bind allow-list"
        ]
    );
    assert_eq!(
        with(|c| c["configs"]["relative"] = json!({ "file": "docker/proxy-n.Caddyfile" })),
        vec!["config `relative` reads host file `docker/proxy-n.Caddyfile`, which is not in the bind allow-list"]
    );
    assert_eq!(with(|c| c["configs"]["more"] = json!({ "environment": "X" })), none());
    assert_eq!(with(|c| c["secrets"]["more"] = json!({ "content": "x" })), none());
}

#[test]
fn volumes_do_not_reach_host_paths() {
    assert_eq!(
        with(|c| c["volumes"]["db"]["driver"] = json!("nfs")),
        vec!["volume `db` sets `driver`; a volume must not reach host paths"]
    );
    assert_eq!(
        with(|c| c["volumes"]["db"]["driver_opts"] = json!({ "type": "none", "o": "bind", "device": "/" })),
        vec!["volume `db` sets `driver_opts`; a volume must not reach host paths"]
    );
    assert_eq!(
        with(|c| {
            c["volumes"]["db"]["driver"] = json!("local");
            c["volumes"]["db"]["driver_opts"] = json!({ "type": "none", "o": "bind", "device": "/etc" });
        }),
        vec!["volume `db` sets `driver_opts`; a volume must not reach host paths"]
    );
    assert_eq!(
        with(|c| c["volumes"]["db"]["external"] = json!(true)),
        vec!["volume `db` is external"]
    );
    assert_eq!(with(|c| c["volumes"]["db"]["external"] = json!(false)), none());
    assert_eq!(with(|c| c["volumes"]["db"]["driver"] = json!("local")), none());
}

#[test]
fn findings_are_sorted_and_do_not_depend_on_the_input_order() {
    let bad = |c: &mut Value| {
        for name in ["zeta", "alpha"] {
            let mut bad = service();
            bad["privileged"] = json!(true);
            bad["cap_add"] = json!(["SYS_ADMIN"]);
            c["services"][name] = bad;
        }
        c["volumes"]["zz"] = json!({ "external": true });
        c["volumes"]["aa"] = json!({ "driver": "nfs" });
        c["secrets"]["zz"] = json!({ "file": "/etc/shadow" });
        c["configs"]["zz"] = json!({ "file": "/etc/hosts" });
        c["services"]["db"]["pid"] = json!("host");
    };
    let expected = vec![
        "service `alpha` is privileged",
        "service `alpha` adds capability `SYS_ADMIN`",
        "service `db` shares the host's `pid` namespace (`pid: host`)",
        "service `zeta` is privileged",
        "service `zeta` adds capability `SYS_ADMIN`",
        "config `zz` reads host file `/etc/hosts`, which is not in the bind allow-list",
        "secret `zz` reads host file `/etc/shadow`, which is not in the bind allow-list",
        "volume `aa` sets `driver`; a volume must not reach host paths",
        "volume `zz` is external",
    ];
    assert_eq!(with(bad), expected);
    // The same config built in the opposite order.
    let mut forward = config();
    bad(&mut forward);
    let reverse = |map: &Value| -> Value {
        let entries: Vec<(String, Value)> = map.as_object().unwrap().clone().into_iter().rev().collect();
        Value::Object(entries.into_iter().collect())
    };
    let mut backward = json!({});
    for key in ["volumes", "secrets", "services", "configs"] {
        backward[key] = reverse(&forward[key]);
    }
    assert_eq!(check(&backward, PROJECT), expected);
    assert_eq!(check(&forward, PROJECT), check(&forward, PROJECT));
}

/// The whole class: whichever service of the platform loses whichever
/// hardening, the check names that service. A new service, profile or knob
/// that a single-case test misses is still covered here.
#[test]
fn every_hardening_knob_is_checked_on_every_service() {
    let knobs = knobs();
    let names: Vec<String> = config()["services"].as_object().unwrap().keys().cloned().collect();
    assert!(names.len() >= 8, "the baseline lost services: {names:?}");
    let mut missed = Vec::new();
    for name in &names {
        for (knob, change) in &knobs {
            let mut config = config();
            change(&mut config["services"][name]);
            let prefix = format!("service `{name}` ");
            if !check(&config, PROJECT)
                .iter()
                .any(|finding| finding.starts_with(&prefix))
            {
                missed.push(format!("{name}: {knob}"));
            }
        }
    }
    assert_eq!(missed, Vec::<String>::new());
}

type Knob = (&'static str, fn(&mut Value));

/// Each takes one piece of hardening away from a service.
fn knobs() -> [Knob; 17] {
    [
        ("privileged", |s| s["privileged"] = json!(true)),
        ("pid", |s| s["pid"] = json!("host")),
        ("ipc", |s| s["ipc"] = json!("host")),
        ("uts", |s| s["uts"] = json!("host")),
        ("userns_mode", |s| s["userns_mode"] = json!("host")),
        ("cgroup", |s| s["cgroup"] = json!("host")),
        ("network_mode", |s| s["network_mode"] = json!("host")),
        (
            "devices",
            |s| s["devices"] = json!([{ "source": "/dev/kmsg", "target": "/dev/kmsg", "permissions": "rwm" }]),
        ),
        ("device_cgroup_rules", |s| {
            s["device_cgroup_rules"] = json!(["a *:* rwm"]);
        }),
        ("cap_add", |s| s["cap_add"] = json!(["SYS_ADMIN"])),
        ("cap_drop", |s| {
            s.as_object_mut().unwrap().remove("cap_drop");
        }),
        ("no-new-privileges", |s| s["security_opt"] = json!([])),
        ("seccomp", |s| {
            s["security_opt"]
                .as_array_mut()
                .unwrap()
                .push(json!("seccomp=unconfined"));
        }),
        ("build", |s| {
            s["build"] = json!({ "context": "/repo", "privileged": true });
        }),
        ("unlisted bind", |s| push_mount(s, bind("/etc", "/host-etc"))),
        ("writable bind", |s| {
            let mut writable = bind("/repo/bi/dags", "/dags");
            writable["read_only"] = json!(false);
            push_mount(s, writable);
        }),
        ("docker.sock", |s| {
            push_mount(s, bind("/var/run/docker.sock", "/var/run/docker.sock"));
        }),
    ]
}

fn push_mount(service: &mut Value, mount: Value) {
    match service.get_mut("volumes").and_then(Value::as_array_mut) {
        Some(volumes) => volumes.push(mount),
        None => service["volumes"] = json!([mount]),
    }
}

/// One allow-list of capabilities: the BI check uses this module's.
#[test]
fn the_bi_check_uses_the_one_capability_list() {
    let bi = include_str!("compose_bi.rs");
    assert!(
        !bi.contains("const CAPABILITIES"),
        "compose_bi.rs keeps its own capability list"
    );
    assert!(
        bi.contains("hardening::CAPABILITIES"),
        "compose_bi.rs must use super::hardening::CAPABILITIES"
    );
}
