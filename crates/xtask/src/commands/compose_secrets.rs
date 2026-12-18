//! `cargo xtask compose-secrets`: every secret a Compose service reads from
//! the volume of `secrets:init` exists, and every `NAME_FILE` the app image
//! gets is one the binary resolves (#277). A file nobody writes stops a
//! service at its start; a `NAME_FILE` the binary does not resolve leaves
//! `NAME` empty without a word (the live server's key, for example).

use serde_json::Value;
use ulb_core::env_files::{FILE_SUFFIX, SECRET_NAMES};
use ulb_core::secrets::FILES;

use crate::read_file;

pub const USAGE: &str = "<config.json>";

/// The directory `secrets:init` writes to, as Compose mounts it.
const DIR: &str = "/run/ulb-secrets/";

pub fn run(args: &[String]) -> Result<(), Vec<String>> {
    let path = args
        .first()
        .ok_or_else(|| vec![format!("usage: cargo xtask compose-secrets {USAGE}")])?;
    let config: Value = serde_json::from_str(&read_file(path)?).map_err(|error| vec![format!("{path}: {error}")])?;
    let problems = check(&config);
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

/// Every string anywhere in `value`.
fn strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => out.push(text),
        Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        Value::Object(map) => map.values().for_each(|item| strings(item, out)),
        _ => {}
    }
}

/// The secret files a text names: each `/run/ulb-secrets/<name>`.
fn named_files(text: &str) -> Vec<&str> {
    text.match_indices(DIR)
        .map(|(start, _)| {
            let rest = &text[start + DIR.len()..];
            let end = rest
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.'))
                .unwrap_or(rest.len());
            &rest[..end]
        })
        .filter(|name| !name.is_empty())
        .collect()
}

/// The problems of a `docker compose config --format json` document.
#[must_use]
pub fn check(config: &Value) -> Vec<String> {
    let Some(services) = config.get("services").and_then(Value::as_object) else {
        return vec!["no services in the configuration".to_owned()];
    };
    let mut problems = Vec::new();
    for (name, service) in services {
        // `secrets:init` itself writes the directory; it names no file.
        let mut texts = Vec::new();
        strings(service, &mut texts);
        let mut unknown: Vec<&str> = texts
            .iter()
            .flat_map(|text| named_files(text))
            .filter(|file| !FILES.contains(file))
            .collect();
        unknown.sort_unstable();
        unknown.dedup();
        problems.extend(
            unknown
                .into_iter()
                .map(|file| format!("service `{name}` reads `{DIR}{file}`, which `secrets:init` does not write")),
        );
        // Only the app image resolves `NAME_FILE` itself; it is the one built here.
        if service.get("build").is_none() {
            continue;
        }
        let Some(environment) = service.get("environment").and_then(Value::as_object) else {
            continue;
        };
        for (variable, value) in environment {
            let Some(setting) = variable.strip_suffix(FILE_SUFFIX) else {
                continue;
            };
            let in_volume = value.as_str().is_some_and(|path| path.starts_with(DIR));
            if in_volume && !SECRET_NAMES.contains(&setting) {
                problems.push(format!(
                    "service `{name}` sets `{variable}`, but the binary resolves no `{setting}` from a file (ulb_core::env_files::SECRET_NAMES)"
                ));
            }
        }
    }
    // The same order whether serde_json keeps the document's order or not.
    problems.sort();
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn write(name: &str, content: &str) -> String {
        let path = std::env::temp_dir().join(format!("xtask-secrets-{name}-{}", std::process::id()));
        std::fs::write(&path, content).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// The shape of compose.yaml after #598: every secret handed out per
    /// consumer. `secrets:init` runs, so the minimality rules apply.
    fn per_consumer() -> Value {
        json!({ "services": {
            "secrets": {
                "build": {},
                "command": ["secrets:init", "--dir", "/run/ulb-secrets", "--groups"],
                "group_add": ["65531", "65533"],
                "volumes": [{ "type": "volume", "source": "secrets", "target": "/run/ulb-secrets" }]
            },
            "app": {
                "build": {},
                "environment": { "APP_KEY_FILE": "/run/ulb-secrets/app_key" },
                "volumes": [{ "type": "volume", "source": "secrets", "target": "/run/ulb-secrets", "read_only": true }]
            },
            "db": {
                "group_add": ["65531"],
                "environment": { "POSTGRES_PASSWORD_FILE": "/run/ulb-secrets/db_password" },
                "volumes": [{ "type": "volume", "source": "secrets", "target": "/run/ulb-secrets", "read_only": true }]
            },
            "redis": {
                "group_add": [65533],
                "command": ["sh", "-c", "cat /run/ulb-secrets/redis_password | x"],
                "volumes": [{ "type": "volume", "source": "secrets", "target": "/run/ulb-secrets", "read_only": true }]
            },
            "live": {
                "group_add": ["65533"],
                "entrypoint": ["sh", "-c",
                    "K=$(cat /run/ulb-secrets/live_app_key) S=$(cat /run/ulb-secrets/live_app_secret) R=$(cat /run/ulb-secrets/redis_password) x"],
                "volumes": [{ "type": "volume", "source": "secrets", "target": "/run/ulb-secrets", "read_only": true }]
            },
            "proxy": { "volumes": [{ "type": "volume", "source": "caddy", "target": "/data" }] }
        } })
    }

    /// `config` with the value at `pointer` set; the last key may be new.
    fn with(mut config: Value, pointer: &str, value: Value) -> Value {
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        match config.pointer_mut(parent).unwrap() {
            Value::Object(map) => {
                map.insert(key.to_owned(), value);
            }
            Value::Array(items) => items[key.parse::<usize>().unwrap()] = value,
            other => panic!("{parent} is {other}"),
        }
        config
    }

    fn without(mut config: Value, service: &str, key: &str) -> Value {
        config["services"][service]
            .as_object_mut()
            .unwrap()
            .remove(key)
            .unwrap();
        config
    }

    #[test]
    fn secrets_handed_out_per_consumer_pass() {
        assert_eq!(check(&per_consumer()), Vec::<String>::new());
        // `db-v3` reads like `db`.
        let v3 = with(
            per_consumer(),
            "/services/db-v3",
            json!({
                "group_add": ["65531"],
                "environment": { "POSTGRES_PASSWORD_FILE": "/run/ulb-secrets/db_password" }
            }),
        );
        assert_eq!(check(&v3), Vec::<String>::new());
    }

    #[test]
    fn an_unlisted_service_must_not_mount_the_secrets_volume() {
        let config = with(
            per_consumer(),
            "/services/proxy/volumes/0/target",
            json!("/run/ulb-secrets"),
        );
        assert_eq!(
            check(&config),
            vec![
                "service `proxy` mounts `/run/ulb-secrets`, but is neither built from the app image nor listed in READERS"
            ]
        );
        // A path below it is not the volume.
        let config = with(
            per_consumer(),
            "/services/proxy/volumes/0/target",
            json!("/run/ulb-secrets-x"),
        );
        assert_eq!(check(&config), Vec::<String>::new());
    }

    #[test]
    fn a_service_with_the_image_of_a_built_one_is_the_app_image() {
        // `keycloak-realm` runs the app image without its own `build`.
        let mut config = with(per_consumer(), "/services/secrets/image", json!("ulb:latest"));
        config = with(
            config,
            "/services/realm",
            json!({
                "image": "ulb:latest",
                "environment": { "APP_KEY_FILE": "/run/ulb-secrets/app_key", "X_FILE": "/run/ulb-secrets/app_key" },
                "volumes": [{ "type": "volume", "source": "secrets", "target": "/run/ulb-secrets", "read_only": true }]
            }),
        );
        let problems = check(&config);
        assert_eq!(
            problems,
            vec![
                "service `realm` sets `X_FILE`, but the binary resolves no `X` from a file (ulb_core::env_files::SECRET_NAMES)"
            ],
            "read as the app image: owner files allowed, its NAME_FILE settings checked"
        );
        // Another image is not the app image.
        let config = with(config, "/services/realm/image", json!("other:1"));
        assert_eq!(check(&config).len(), 3, "{:?}", check(&config));
    }

    #[test]
    fn a_reader_outside_the_app_image_reads_only_its_files() {
        let config = with(
            per_consumer(),
            "/services/redis/command/2",
            json!("cat /run/ulb-secrets/redis_password /run/ulb-secrets/live_app_secret | x"),
        );
        assert_eq!(
            check(&config),
            vec!["service `redis` reads `/run/ulb-secrets/live_app_secret`, which READERS does not grant it"]
        );
        // The database's password is for the database only.
        let config = with(
            per_consumer(),
            "/services/live/environment",
            json!({ "X_FILE": "/run/ulb-secrets/db_password" }),
        );
        assert_eq!(
            check(&config),
            vec!["service `live` reads `/run/ulb-secrets/db_password`, which READERS does not grant it"]
        );
        // A service in no READERS entry and without the volume, naming a known file.
        let config = with(
            per_consumer(),
            "/services/proxy/command",
            json!(["cat", "/run/ulb-secrets/redis_password"]),
        );
        assert_eq!(
            check(&config),
            vec!["service `proxy` reads `/run/ulb-secrets/redis_password`, which READERS does not grant it"]
        );
    }

    #[test]
    fn a_group_file_needs_the_group_of_its_reader() {
        let config = without(per_consumer(), "redis", "group_add");
        assert_eq!(
            check(&config),
            vec![
                "service `redis` reads `/run/ulb-secrets/redis_password` without `group_add` 65533 (ulb_core::secrets::Reader::gid)"
            ]
        );
        // Another group is no help, and the database's group is the wrong one.
        let config = with(per_consumer(), "/services/live/group_add", json!(["1000", 65534]));
        assert_eq!(
            check(&config),
            vec![
                "service `live` reads `/run/ulb-secrets/live_app_key` without `group_add` 65533 (ulb_core::secrets::Reader::gid)",
                "service `live` reads `/run/ulb-secrets/live_app_secret` without `group_add` 65533 (ulb_core::secrets::Reader::gid)",
                "service `live` reads `/run/ulb-secrets/redis_password` without `group_add` 65533 (ulb_core::secrets::Reader::gid)",
            ]
        );
        let config = with(per_consumer(), "/services/db/group_add", json!(["65533"]));
        assert_eq!(
            check(&config),
            vec![
                "service `db` reads `/run/ulb-secrets/db_password` without `group_add` 65531 (ulb_core::secrets::Reader::gid)",
                "service `db` holds `group_add` 65533, but reads no file of that group (ulb_core::secrets::Reader::gid)",
            ]
        );
    }

    #[test]
    fn a_reader_does_not_join_the_group_of_another() {
        let config = with(per_consumer(), "/services/redis/group_add", json!([65533, "65531"]));
        assert_eq!(
            check(&config),
            vec!["service `redis` holds `group_add` 65531, but reads no file of that group (ulb_core::secrets::Reader::gid)"]
        );
        let config = with(per_consumer(), "/services/live/group_add", json!(["65533", 65531]));
        assert_eq!(
            check(&config),
            vec!["service `live` holds `group_add` 65531, but reads no file of that group (ulb_core::secrets::Reader::gid)"]
        );
        // Groups of no reader are not ours to judge.
        let config = with(per_consumer(), "/services/redis/group_add", json!([65533, "1000"]));
        assert_eq!(check(&config), Vec::<String>::new());
    }

    #[test]
    fn an_owner_file_is_for_the_app_image_only() {
        let config = with(
            per_consumer(),
            "/services/redis/command/2",
            json!("cat /run/ulb-secrets/redis_password /run/ulb-secrets/app_key | x"),
        );
        // Reported once, as the owner's file, not again as missing from READERS.
        assert_eq!(
            check(&config),
            vec!["service `redis` reads `/run/ulb-secrets/app_key`, which only the app image may read"]
        );
    }

    #[test]
    fn a_file_no_outside_reader_needs_is_not_left_open() {
        // Without `live`, its two files are group-readable for nobody.
        let config = without(per_consumer(), "live", "entrypoint");
        assert_eq!(
            check(&config),
            vec![
                "service `live` holds `group_add` 65533, but reads no file of that group (ulb_core::secrets::Reader::gid)",
                "`/run/ulb-secrets/live_app_key` is readable beyond the app image (ulb_core::secrets::ACCESS), but no other service reads it",
                "`/run/ulb-secrets/live_app_secret` is readable beyond the app image (ulb_core::secrets::ACCESS), but no other service reads it",
            ]
        );
        // The same for the database's password.
        let config = without(per_consumer(), "db", "environment");
        assert_eq!(
            check(&config),
            vec![
                "service `db` holds `group_add` 65531, but reads no file of that group (ulb_core::secrets::Reader::gid)",
                "`/run/ulb-secrets/db_password` is readable beyond the app image (ulb_core::secrets::ACCESS), but no other service reads it"
            ]
        );
        // Small configurations without `secrets:init` are not held to d1.
        let config = without(without(per_consumer(), "live", "entrypoint"), "secrets", "command");
        assert_eq!(
            check(&config),
            vec!["service `live` holds `group_add` 65533, but reads no file of that group (ulb_core::secrets::Reader::gid)"]
        );
    }

    #[test]
    fn secrets_init_joins_every_reader_group_and_hands_files_to_them() {
        let config = without(per_consumer(), "secrets", "group_add");
        assert_eq!(
            check(&config),
            vec![
                "service `secrets` runs `secrets:init` without `group_add` 65531 (ulb_core::secrets::Reader::gid)",
                "service `secrets` runs `secrets:init` without `group_add` 65533 (ulb_core::secrets::Reader::gid)",
            ]
        );
        let config = with(per_consumer(), "/services/secrets/group_add", json!(["65533"]));
        assert_eq!(
            check(&config),
            vec!["service `secrets` runs `secrets:init` without `group_add` 65531 (ulb_core::secrets::Reader::gid)"]
        );
        let config = with(
            per_consumer(),
            "/services/secrets/command",
            json!(["secrets:init", "--dir", "/run/ulb-secrets"]),
        );
        assert_eq!(
            check(&config),
            vec!["service `secrets` runs `secrets:init` without `--groups`"]
        );
        // The old flag of the first design is no substitute.
        let config = with(
            per_consumer(),
            "/services/secrets/command",
            json!(["secrets:init", "--shared-group", "65533"]),
        );
        assert_eq!(
            check(&config),
            vec!["service `secrets` runs `secrets:init` without `--groups`"]
        );
    }

    #[test]
    fn known_files_and_resolved_settings_pass() {
        let config = json!({ "services": {
            "app": { "build": {}, "environment": {
                "APP_KEY_FILE": "/run/ulb-secrets/app_key",
                "REVERB_APP_SECRET_FILE": "/run/ulb-secrets/live_app_secret",
                // A host secret the app reads itself, outside the volume.
                "ZONE_N_API_TOKEN_FILE": "/run/secrets/n_api_token",
                "LOG_LEVEL": "info"
            } },
            "redis": { "group_add": ["65533"], "command": ["sh", "-c", "cat /run/ulb-secrets/redis_password | x"] },
            "secrets": { "build": {}, "volumes": [{ "target": "/run/ulb-secrets" }] }
        } });
        assert_eq!(check(&config), Vec::<String>::new());
    }

    #[test]
    fn a_file_nobody_writes_fails_wherever_it_is_named() {
        let config = json!({ "services": {
            "live": { "entrypoint": ["sh", "-c", "K=\"$(cat /run/ulb-secrets/live_key)\" exec x"] },
            "db": { "environment": { "POSTGRES_PASSWORD_FILE": "/run/ulb-secrets/db_pass" } }
        } });
        assert_eq!(
            check(&config),
            vec![
                "service `db` reads `/run/ulb-secrets/db_pass`, which `secrets:init` does not write",
                "service `live` reads `/run/ulb-secrets/live_key`, which `secrets:init` does not write",
            ]
        );
    }

    #[test]
    fn a_setting_the_binary_does_not_resolve_fails_only_for_the_app_image() {
        let config = json!({ "services": {
            "app": { "build": {}, "environment": { "REVERB_HOST_FILE": "/run/ulb-secrets/app_key" } },
            "db": { "environment": { "POSTGRES_PASSWORD_FILE": "/run/ulb-secrets/db_password" } }
        } });
        assert_eq!(
            check(&config),
            vec![
                "service `app` sets `REVERB_HOST_FILE`, but the binary resolves no `REVERB_HOST` from a file (ulb_core::env_files::SECRET_NAMES)"
            ]
        );
    }

    #[test]
    fn findings_and_bad_input_fail() {
        let bad = write("bad", r#"{"services": {"x": {"command": "/run/ulb-secrets/nope"}}}"#);
        assert_eq!(run(std::slice::from_ref(&bad)).unwrap_err().len(), 1);
        let fine = write("fine", r#"{"services": {"x": {}}}"#);
        assert_eq!(run(&[fine]), Ok(()));
        let broken = write("broken", "not json");
        assert!(run(std::slice::from_ref(&broken)).unwrap_err()[0].starts_with(&broken));
        assert_eq!(
            run(&[]).unwrap_err(),
            vec![format!("usage: cargo xtask compose-secrets {USAGE}")]
        );
        assert_eq!(check(&json!({})), vec!["no services in the configuration"]);
    }
}
