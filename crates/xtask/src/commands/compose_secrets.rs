//! `cargo xtask compose-secrets`: every secret a Compose service reads from
//! the volume of `secrets:init` exists, and every `NAME_FILE` the app image
//! gets is one the binary resolves (#277). Each service reads only its own
//! files, through the group of its reader (#598). A file nobody writes stops a
//! service at its start; a `NAME_FILE` the binary does not resolve leaves
//! `NAME` empty without a word (the live server's key, for example).

use serde_json::Value;
use ulb_core::env_files::{FILE_SUFFIX, SECRET_NAMES};
use ulb_core::secrets::{ACCESS, Access, FILES, Reader, access};

use crate::read_file;

pub const USAGE: &str = "<config.json>";

/// The directory `secrets:init` writes to, as Compose mounts it.
const DIR: &str = "/run/ulb-secrets/";

/// The files each service outside the app image may read. The app image
/// (a service built, or run from an image that is built) reads all.
const READERS: &[(&str, &[&str])] = &[
    ("db", &["db_password"]),
    ("db-v3", &["db_password"]),
    ("redis", &["redis_password"]),
    ("live", &["live_app_key", "live_app_secret", "redis_password"]),
];

/// The group a reader needs and what names it.
const GID_SOURCE: &str = "ulb_core::secrets::Reader::gid";

const READERS_ALL: [Reader; 2] = [Reader::Db, Reader::Live];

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

/// The group ids of a service's `group_add`, strings or numbers.
fn group_add(service: &Value) -> Vec<u32> {
    service
        .get("group_add")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|group| group.as_u64().or_else(|| group.as_str()?.parse().ok()))
        .filter_map(|gid| u32::try_from(gid).ok())
        .collect()
}

/// The words of a service's `command` and `entrypoint`.
fn words(service: &Value) -> Vec<&str> {
    ["entrypoint", "command"]
        .iter()
        .filter_map(|key| service.get(key)?.as_array())
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// The `(source, target)` of each volume a service mounts.
fn mounts(service: &Value) -> impl Iterator<Item = (&str, &str)> {
    service
        .get("volumes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|volume| {
            let field = |key| volume.get(key).and_then(Value::as_str).unwrap_or_default();
            (field("source"), field("target"))
        })
}

/// The volumes mounted at [`DIR`] by any service: the secrets volumes.
fn secret_volumes(services: &serde_json::Map<String, Value>) -> Vec<&str> {
    let mut sources: Vec<&str> = services
        .values()
        .flat_map(mounts)
        .filter(|(source, target)| !source.is_empty() && *target == DIR.trim_end_matches('/'))
        .map(|(source, _)| source)
        .collect();
    sources.sort_unstable();
    sources.dedup();
    sources
}

/// Whether a service mounts a secrets volume, at [`DIR`] or elsewhere
/// (not a path below it).
fn mounts_secrets(service: &Value, secret_volumes: &[&str]) -> bool {
    mounts(service).any(|(source, target)| target == DIR.trim_end_matches('/') || secret_volumes.contains(&source))
}

/// Capabilities with which root passes the file modes of the secrets.
const PASSING_CAPS: &[&str] = &["ALL", "DAC_OVERRIDE", "DAC_READ_SEARCH", "FOWNER", "CHOWN"];

/// The problems of how a service outside the app image reaches the secrets
/// volume: at another path, through `volumes_from`, or as a user the file
/// modes do not hold against.
fn mount_problems(
    name: &str,
    service: &Value,
    services: &serde_json::Map<String, Value>,
    secret_volumes: &[&str],
    problems: &mut Vec<String>,
) {
    for (source, target) in mounts(service) {
        if secret_volumes.contains(&source) && target != DIR.trim_end_matches('/') {
            problems.push(format!(
                "service `{name}` mounts the secrets volume `{source}` at `{target}`, not at `{}`",
                DIR.trim_end_matches('/')
            ));
        }
    }
    let entries = service.get("volumes_from").and_then(Value::as_array).into_iter().flatten();
    for entry in entries.filter_map(Value::as_str) {
        let other = entry.strip_prefix("service:").unwrap_or(entry);
        let other = other.split(':').next().unwrap_or_default();
        if services.get(other).is_some_and(|other| mounts_secrets(other, secret_volumes)) {
            problems.push(format!(
                "service `{name}` takes the secrets volume through `volumes_from` `{entry}`"
            ));
        }
    }
    // An unlisted service with the volume fails anyway; a reader's identity is judged here.
    if !mounts_secrets(service, secret_volumes) || !READERS.iter().any(|(reader, _)| *reader == name) {
        return;
    }
    let user = service.get("user").and_then(Value::as_str).unwrap_or_default();
    let uid = user.split(':').next().unwrap_or_default();
    if uid == "65532" {
        problems.push(format!(
            "service `{name}` mounts the secrets volume as user 65532, which owns every secret file"
        ));
    }
    // Without `user`, the image decides, perhaps root.
    let caps = |key| -> Vec<&str> {
        service
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|cap| cap.strip_prefix("CAP_").unwrap_or(cap))
            .collect()
    };
    let capable = !caps("cap_drop").contains(&"ALL") || caps("cap_add").iter().any(|cap| PASSING_CAPS.contains(cap));
    if matches!(uid, "" | "0" | "root") && capable {
        problems.push(format!(
            "service `{name}` may run as root with capabilities that pass file modes; it needs `cap_drop: [ALL]`"
        ));
    }
}

/// The problems of `secrets:init` itself: every reader's group and `--groups`.
fn init_problems(name: &str, service: &Value, problems: &mut Vec<String>) {
    let own_groups = group_add(service);
    for reader in READERS_ALL {
        if !own_groups.contains(&reader.gid()) {
            problems.push(format!(
                "service `{name}` runs `secrets:init` without `group_add` {} ({GID_SOURCE})",
                reader.gid()
            ));
        }
    }
    if !words(service).contains(&"--groups") {
        problems.push(format!("service `{name}` runs `secrets:init` without `--groups`"));
    }
}

/// The problems of a service outside the app image: `files` are the known
/// secret files it names.
fn outside_problems(name: &str, service: &Value, files: &[&str], secret_volumes: &[&str], problems: &mut Vec<String>) {
    let own_groups = group_add(service);
    let granted = READERS.iter().find(|(reader, _)| *reader == name).map(|(_, granted)| *granted);
    if granted.is_none() && mounts_secrets(service, secret_volumes) {
        problems.push(format!(
            "service `{name}` mounts `{}`, but is neither built from the app image nor listed in READERS",
            DIR.trim_end_matches('/')
        ));
    }
    for file in files {
        match access(file) {
            Some(Access::Owner) | None => problems.push(format!(
                "service `{name}` reads `{DIR}{file}`, which only the app image may read"
            )),
            Some(Access::Group(_)) if !granted.is_some_and(|granted| granted.contains(file)) => problems.push(format!(
                "service `{name}` reads `{DIR}{file}`, which READERS does not grant it"
            )),
            Some(Access::Group(reader)) if !own_groups.contains(&reader.gid()) => problems.push(format!(
                "service `{name}` reads `{DIR}{file}` without `group_add` {} ({GID_SOURCE})",
                reader.gid()
            )),
            Some(Access::Group(_)) => {}
        }
    }
    // One reader must not join the group of another.
    for reader in READERS_ALL {
        let reads_its_files = files.iter().any(|file| access(file) == Some(Access::Group(reader)));
        if own_groups.contains(&reader.gid()) && !reads_its_files {
            problems.push(format!(
                "service `{name}` holds `group_add` {}, but reads no file of that group ({GID_SOURCE})",
                reader.gid()
            ));
        }
    }
}

/// The problems of a service of the app image: the `NAME_FILE` settings the
/// binary does not resolve.
fn app_problems(name: &str, service: &Value, problems: &mut Vec<String>) {
    let Some(environment) = service.get("environment").and_then(Value::as_object) else {
        return;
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

/// A file handed to a group nobody outside the app image reads is open for nothing.
fn unread_problems(named_outside: &[&str], problems: &mut Vec<String>) {
    for (file, access) in ACCESS {
        if matches!(access, Access::Group(_)) && !named_outside.contains(file) {
            problems.push(format!(
                "`{DIR}{file}` is readable beyond the app image (ulb_core::secrets::ACCESS), but no other service reads it"
            ));
        }
    }
}

/// The problems of a `docker compose config --format json` document.
#[must_use]
pub fn check(config: &Value) -> Vec<String> {
    let Some(services) = config.get("services").and_then(Value::as_object) else {
        return vec!["no services in the configuration".to_owned()];
    };
    // The app image: built here, or run from the image another service builds
    // (`keycloak-realm`).
    let built: Vec<&str> = services
        .values()
        .filter(|service| service.get("build").is_some())
        .filter_map(|service| service.get("image")?.as_str())
        .collect();
    let is_app = |service: &Value| {
        service.get("build").is_some()
            || service
                .get("image")
                .and_then(Value::as_str)
                .is_some_and(|image| built.contains(&image))
    };
    let secret_volumes = secret_volumes(services);
    let mut problems = Vec::new();
    // Files some service outside the app image names, and whether `secrets:init` runs here.
    let mut named_outside: Vec<&str> = Vec::new();
    let mut inits = false;
    for (name, service) in services {
        // `secrets:init` itself writes the directory; it names no file.
        let mut texts = Vec::new();
        strings(service, &mut texts);
        let mut files: Vec<&str> = texts.iter().flat_map(|text| named_files(text)).collect();
        files.sort_unstable();
        files.dedup();
        problems.extend(
            files
                .iter()
                .filter(|file| !FILES.contains(file))
                .map(|file| format!("service `{name}` reads `{DIR}{file}`, which `secrets:init` does not write")),
        );
        files.retain(|file| FILES.contains(file));
        if words(service).contains(&"secrets:init") {
            inits = true;
            init_problems(name, service, &mut problems);
        }
        if is_app(service) {
            app_problems(name, service, &mut problems);
        } else {
            named_outside.extend(&files);
            outside_problems(name, service, &files, &secret_volumes, &mut problems);
            mount_problems(name, service, services, &secret_volumes, &mut problems);
        }
    }
    if inits {
        unread_problems(&named_outside, &mut problems);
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
                "user": "70:70",
                "group_add": ["65531"],
                "environment": { "POSTGRES_PASSWORD_FILE": "/run/ulb-secrets/db_password" },
                "volumes": [{ "type": "volume", "source": "secrets", "target": "/run/ulb-secrets", "read_only": true }]
            },
            "redis": {
                "user": "999:1000",
                "group_add": [65533],
                "command": ["sh", "-c", "cat /run/ulb-secrets/redis_password | x"],
                "volumes": [{ "type": "volume", "source": "secrets", "target": "/run/ulb-secrets", "read_only": true }]
            },
            "live": {
                "cap_drop": ["ALL"],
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
        assert_eq!(
            check(&config),
            vec![
                "service `realm` mounts `/run/ulb-secrets`, but is neither built from the app image nor listed in READERS",
                "service `realm` reads `/run/ulb-secrets/app_key`, which only the app image may read",
            ]
        );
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
                "service `db` holds `group_add` 65533, but reads no file of that group (ulb_core::secrets::Reader::gid)",
                "service `db` reads `/run/ulb-secrets/db_password` without `group_add` 65531 (ulb_core::secrets::Reader::gid)",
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
                "`/run/ulb-secrets/live_app_key` is readable beyond the app image (ulb_core::secrets::ACCESS), but no other service reads it",
                "`/run/ulb-secrets/live_app_secret` is readable beyond the app image (ulb_core::secrets::ACCESS), but no other service reads it",
                "service `live` holds `group_add` 65533, but reads no file of that group (ulb_core::secrets::Reader::gid)",
            ]
        );
        // The same for the database's password.
        let config = without(per_consumer(), "db", "environment");
        assert_eq!(
            check(&config),
            vec![
                "`/run/ulb-secrets/db_password` is readable beyond the app image (ulb_core::secrets::ACCESS), but no other service reads it",
                "service `db` holds `group_add` 65531, but reads no file of that group (ulb_core::secrets::Reader::gid)",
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

    /// The secrets volume is the secrets volume wherever it is mounted:
    /// below another path, no file a service reads there is checked.
    #[test]
    fn the_secrets_volume_at_another_path_or_through_volumes_from_fails() {
        let config = with(per_consumer(), "/services/proxy/volumes/0/source", json!("secrets"));
        assert_eq!(
            check(&config),
            vec![
                "service `proxy` mounts `/run/ulb-secrets`, but is neither built from the app image nor listed in READERS",
                "service `proxy` mounts the secrets volume `secrets` at `/data`, not at `/run/ulb-secrets`",
            ]
        );
        let config = with(per_consumer(), "/services/redis/volumes/0/target", json!("/s"));
        assert_eq!(
            check(&config),
            vec!["service `redis` mounts the secrets volume `secrets` at `/s`, not at `/run/ulb-secrets`"]
        );
        // `volumes_from` hands over every mount of the other service.
        for entry in ["db", "db:ro", "service:db", "service:db:rw"] {
            let config = with(per_consumer(), "/services/proxy/volumes_from", json!([entry]));
            assert_eq!(
                check(&config),
                vec![format!(
                    "service `proxy` takes the secrets volume through `volumes_from` `{entry}`"
                )],
                "{entry}"
            );
        }
        // A service without the secrets volume is fine to take mounts from.
        let config = with(per_consumer(), "/services/redis/volumes_from", json!(["proxy"]));
        assert_eq!(check(&config), Vec::<String>::new());
    }

    /// File modes only hold against a reader that neither owns the files
    /// (the app user) nor passes modes as root with its capabilities.
    #[test]
    fn a_reader_is_neither_the_app_user_nor_a_capable_root() {
        let config = with(per_consumer(), "/services/redis/user", json!("65532:1000"));
        assert_eq!(
            check(&config),
            vec!["service `redis` mounts the secrets volume as user 65532, which owns every secret file"]
        );
        let root = "may run as root with capabilities that pass file modes; it needs `cap_drop: [ALL]`";
        let config = without(per_consumer(), "live", "cap_drop");
        assert_eq!(check(&config), vec![format!("service `live` {root}")]);
        let config = with(per_consumer(), "/services/live/cap_add", json!(["DAC_OVERRIDE"]));
        assert_eq!(check(&config), vec![format!("service `live` {root}")]);
        let config = with(per_consumer(), "/services/db/user", json!("0"));
        assert_eq!(check(&config), vec![format!("service `db` {root}")]);
        let config = with(per_consumer(), "/services/db/user", json!("root:70"));
        assert_eq!(check(&config), vec![format!("service `db` {root}")]);
        // Root without capabilities is just another user to the file modes.
        let config = with(per_consumer(), "/services/live/user", json!("0:0"));
        assert_eq!(check(&config), Vec::<String>::new());
        let config = with(per_consumer(), "/services/live/cap_add", json!(["NET_BIND_SERVICE"]));
        assert_eq!(check(&config), Vec::<String>::new());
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
            "db": { "group_add": ["65531"], "environment": { "POSTGRES_PASSWORD_FILE": "/run/ulb-secrets/db_password" } }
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
