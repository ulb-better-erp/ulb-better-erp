//! Every directory the image hands to the app user is mounted in every
//! read-only service of the app (part of `cargo xtask compose-limits`,
//! `okf/ops/docker.md`).
//!
//! Found 2026-12-10 (#273): the root file system of the app services is
//! read-only and `/app/storage/app` was no volume, so uploads failed only
//! in Compose. The directories come from the Dockerfile itself (the
//! `mkdir -p /out/...` of the directories copied with
//! `--chown=65532:65532`), so a new writable directory needs a mount
//! before CI passes. A service that never writes one declares it in its
//! label `ulb.unwritten` (comma-separated paths).

use serde_json::Value;

/// The Dockerfile as built, read at compile time.
pub const DOCKERFILE: &str = include_str!("../../../Dockerfile");

/// The user the app runs as; directories owned by it are its writable ones.
const APP_USER: &str = "--chown=65532:65532";

/// Directories the image creates for the app user: each `mkdir -p` path
/// under the source of a `COPY --chown=65532:65532 <source> <target>`,
/// moved to its target.
#[must_use]
pub fn writable_dirs(dockerfile: &str) -> Vec<String> {
    let copies: Vec<(&str, &str)> = dockerfile
        .lines()
        .filter(|line| line.trim_start().starts_with("COPY") && line.contains(APP_USER))
        .filter_map(|line| {
            let words: Vec<&str> = line.split_whitespace().collect();
            match words.as_slice() {
                [.., source, target] => Some((*source, *target)),
                _ => None,
            }
        })
        .collect();
    let mut dirs: Vec<String> = dockerfile
        .split_whitespace()
        .filter(|word| word.starts_with("/out/"))
        .filter_map(|word| {
            copies.iter().find_map(|(source, target)| {
                let rest = word.strip_prefix(source)?;
                (rest.is_empty() || rest.starts_with('/')).then(|| format!("{target}{rest}"))
            })
        })
        .collect();
    dirs.sort();
    dirs.dedup();
    // Only the deepest ones: a parent is covered when its children are.
    let leaves: Vec<String> = dirs
        .iter()
        .filter(|dir| !dirs.iter().any(|other| other.starts_with(&format!("{dir}/"))))
        .cloned()
        .collect();
    leaves
}

fn under(path: &str, mount: &str) -> bool {
    let mount = mount.trim_end_matches('/');
    path == mount || path.starts_with(&format!("{mount}/"))
}

fn mounts(service: &Value) -> Vec<String> {
    let volumes = service
        .get("volumes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|volume| match volume {
            Value::String(short) => short.split(':').nth(1).map(str::to_owned),
            other => other.get("target").and_then(Value::as_str).map(str::to_owned),
        });
    let tmpfs = match service.get("tmpfs") {
        Some(Value::Array(paths)) => paths.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        Some(Value::String(path)) => vec![path.clone()],
        _ => Vec::new(),
    };
    volumes
        .chain(
            tmpfs
                .into_iter()
                .map(|path| path.split(':').next().unwrap_or_default().to_owned()),
        )
        .collect()
}

fn unwritten(service: &Value) -> Vec<String> {
    service
        .get("labels")
        .and_then(|labels| labels.get("ulb.unwritten"))
        .and_then(Value::as_str)
        .map(|list| {
            list.split(',')
                .map(|path| path.trim().to_owned())
                .filter(|path| !path.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// Findings: a read-only service of the app image (image name contains
/// `ulb-better-erp`) without a mount for a writable directory it does not
/// declare as unwritten.
#[must_use]
/// Is `image` one of the app's own images (`ulb-better-erp:local`,
/// `ulb-better-erp-v3:ci`, `ghcr.io/ulb-better-erp/ulb-better-erp:sha-...`)?
/// Only the repository name counts: the mirror's images
/// (`ghcr.io/ulb-better-erp/mirror/library/redis:...`) live under the same
/// owner but are not the app.
fn is_app_image(image: &str) -> bool {
    let without_digest = image.split('@').next().unwrap_or_default();
    let last = without_digest.rsplit('/').next().unwrap_or_default();
    let name = last.split(':').next().unwrap_or_default();
    name == "ulb-better-erp" || name.starts_with("ulb-better-erp-")
}

pub fn check(config: &Value, dockerfile: &str) -> Vec<String> {
    let dirs = writable_dirs(dockerfile);
    if dirs.is_empty() {
        return vec!["Dockerfile: no directory for the app user found (COPY --chown=65532:65532)".to_owned()];
    }
    let Some(services) = config.get("services").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut names: Vec<&String> = services.keys().collect();
    names.sort();
    let mut problems = Vec::new();
    for name in names {
        let service = &services[name];
        let app = service.get("image").and_then(Value::as_str).is_some_and(is_app_image);
        if !app || service.get("read_only") != Some(&Value::Bool(true)) {
            continue;
        }
        let mounts = mounts(service);
        let unwritten = unwritten(service);
        for dir in &dirs {
            let covered = mounts.iter().any(|mount| under(dir, mount)) || unwritten.iter().any(|path| under(dir, path));
            if !covered {
                problems.push(format!(
                    "service `{name}`: `{dir}` is writable for the app but the root file system is read-only; \
                     mount a volume or tmpfs there, or list it in the label `ulb.unwritten`"
                ));
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const DOCKERFILE: &str = "RUN mkdir -p /out/app/storage/app/public /out/app/storage/logs /out/run/s \\\n\
        && cp x /out/ulb\n\
        COPY --from=server /out/ulb /ulb\n\
        COPY --from=server --chown=65532:65532 /out/app/storage /app/storage\n\
        COPY --from=server --chown=65532:65532 /out/run/s /run/s\n";

    #[test]
    fn the_writable_directories_come_from_the_dockerfile() {
        assert_eq!(
            writable_dirs(DOCKERFILE),
            ["/app/storage/app/public", "/app/storage/logs", "/run/s"]
        );
    }

    #[test]
    fn the_real_dockerfile_hands_its_storage_to_the_app_user() {
        let dirs = writable_dirs(super::DOCKERFILE);
        assert!(dirs.iter().any(|dir| dir.starts_with("/app/storage/app")), "{dirs:?}");
        assert!(dirs.contains(&"/app/storage/logs".to_owned()), "{dirs:?}");
    }

    fn service(volumes: &Value, tmpfs: &Value, labels: &Value) -> Value {
        json!({ "services": { "app": {
            "image": "ghcr.io/o/ulb-better-erp:sha-1", "read_only": true,
            "volumes": volumes, "tmpfs": tmpfs, "labels": labels,
        } } })
    }

    #[test]
    fn every_writable_directory_needs_a_mount() {
        let config = service(
            &json!([{ "type": "volume", "source": "s", "target": "/run/s", "read_only": true }]),
            &json!(["/app/storage/logs:uid=1"]),
            &json!({}),
        );
        assert_eq!(check(&config, DOCKERFILE).len(), 1);
        assert!(check(&config, DOCKERFILE)[0].contains("`/app/storage/app/public`"));
    }

    #[test]
    fn volumes_tmpfs_short_syntax_and_declared_paths_cover_them() {
        let full = service(
            &json!(["storage:/app/storage/app", { "target": "/run/s" }]),
            &json!("/app/storage/logs"),
            &json!({}),
        );
        assert_eq!(check(&full, DOCKERFILE), Vec::<String>::new());
        let declared = service(
            &json!([{ "target": "/run/s" }]),
            &json!(["/app/storage/logs"]),
            &json!({ "ulb.unwritten": "/app/storage/app" }),
        );
        assert_eq!(check(&declared, DOCKERFILE), Vec::<String>::new());
    }

    #[test]
    fn writable_services_and_other_images_are_left_alone() {
        let writable = json!({ "services": { "app": { "image": "ulb-better-erp:local" } } });
        assert_eq!(check(&writable, DOCKERFILE), Vec::<String>::new());
        let db = json!({ "services": { "db": { "image": "postgres:18", "read_only": true } } });
        assert_eq!(check(&db, DOCKERFILE), Vec::<String>::new());
    }

    /// The mirror's images share the app's owner on ghcr.io (#595): only the
    /// repository name makes an image the app's.
    #[test]
    fn only_the_apps_own_repository_counts_as_the_app() {
        for app in [
            "ulb-better-erp:local",
            "ulb-better-erp-v3:ci",
            "ghcr.io/ulb-better-erp/ulb-better-erp:sha-abc",
            "ghcr.io/ulb-better-erp/ulb-better-erp@sha256:0",
        ] {
            assert!(is_app_image(app), "{app}");
        }
        for other in [
            "ghcr.io/ulb-better-erp/mirror/library/redis:8-alpine@sha256:0",
            "ghcr.io/ulb-better-erp/mirror/library/caddy:2.11-alpine",
            "postgres:18",
            "ulb-better-erpx:local",
        ] {
            assert!(!is_app_image(other), "{other}");
        }
        let mirror = json!({ "services": { "cache": {
            "image": "ghcr.io/ulb-better-erp/mirror/library/redis:8-alpine@sha256:0", "read_only": true
        } } });
        assert_eq!(check(&mirror, DOCKERFILE), Vec::<String>::new());
    }

    #[test]
    fn a_dockerfile_without_app_directories_is_a_finding() {
        assert_eq!(check(&json!({}), "FROM scratch\n").len(), 1);
    }
}
