//! No container image comes from Docker Hub (`okf/ops/docker.md`, "Image
//! sources"). On 2026-12-16 from about 20:15 UTC every CI pull from
//! Docker Hub failed (`auth.docker.io/token: 429 Too Many Requests`,
//! `authentication required`), which failed every pull request at once.
//! So each image names its registry: `mirror.gcr.io` (Google's mirror of
//! Docker Hub, same digests, no account) or the publisher's own registry
//! (`ghcr.io`, ...). This test reads every place that pulls an image (the
//! workflows, the Dockerfile, the Compose files) and fails on a reference
//! without a registry host or with `docker.io`.

fn read(path: &str) -> String {
    std::fs::read_to_string(format!("{}/{path}", env!("CARGO_MANIFEST_DIR")))
        .unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// The files that pull images: every workflow, the Dockerfile, every
/// `compose*.yaml` at the top of the repository.
fn sources() -> Vec<String> {
    let root = env!("CARGO_MANIFEST_DIR");
    let mut files: Vec<String> = std::fs::read_dir(format!("{root}/.github/workflows"))
        .unwrap()
        .map(|entry| format!(".github/workflows/{}", entry.unwrap().file_name().to_string_lossy()))
        .filter(|name| name.ends_with(".yml") || name.ends_with(".yaml"))
        .collect();
    files.extend(
        std::fs::read_dir(root)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("compose") && (name.ends_with(".yaml") || name.ends_with(".yml"))),
    );
    files.push("Dockerfile".to_owned());
    files.sort();
    files
}

/// Options of `docker run` that take the next word as their value.
const WITH_VALUE: [&str; 12] = [
    "-v",
    "--volume",
    "-e",
    "--env",
    "--network",
    "--entrypoint",
    "-w",
    "--workdir",
    "--name",
    "--env-file",
    "-u",
    "--user",
];

/// The image references of one file's text: the value of `image:`, the
/// image of `FROM` (not `scratch`, not an earlier stage) and of
/// `docker run`. A value that is a variable (`$...`, `"$...`) is skipped:
/// those are the images the workflow builds itself.
fn references(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut stages: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim) {
        let line = line.strip_prefix("- ").unwrap_or(line);
        if let Some(value) = line.strip_prefix("image:") {
            let value = value.trim().trim_matches(['"', '\'']);
            let value = value.rsplit_once(' ').map_or(value, |(_, last)| last);
            if !value.is_empty() && !value.starts_with('$') && !value.starts_with(['&', '*']) {
                found.push(value.to_owned());
            }
        }
        // The Dockerfile frontend and BuildKit itself are images too.
        for prefix in ["# syntax=", "driver-opts: image="] {
            if let Some(image) = line.strip_prefix(prefix) {
                found.push(image.trim().to_owned());
            }
        }
        if let Some(rest) = line.strip_prefix("FROM ") {
            let words: Vec<&str> = rest.split_whitespace().filter(|word| !word.starts_with("--")).collect();
            if let Some(image) = words.first()
                && *image != "scratch"
                && !stages.iter().any(|stage| stage == image)
            {
                found.push((*image).to_owned());
            }
            if let [_, as_word, stage] = words.as_slice()
                && as_word.eq_ignore_ascii_case("as")
            {
                stages.push((*stage).to_owned());
            }
        }
        for (_, after) in line
            .match_indices("docker run ")
            .map(|(at, _)| line.split_at(at + "docker run ".len()))
        {
            let mut words = after.split_whitespace();
            while let Some(word) = words.next() {
                if WITH_VALUE.contains(&word) {
                    words.next();
                } else if !word.starts_with('-') {
                    if !word.starts_with('$') && !word.starts_with("\"$") {
                        found.push(word.to_owned());
                    }
                    break;
                }
            }
        }
    }
    found
}

/// Docker Hub is the registry of a reference whose first part is no host
/// (no `.` or `:` in it, not `localhost`), or names `docker.io` itself.
fn from_docker_hub(reference: &str) -> bool {
    let first = reference.split('/').next().unwrap_or_default();
    let has_host = reference.contains('/') && (first.contains('.') || first.contains(':') || first == "localhost");
    !has_host || first == "docker.io" || first.ends_with(".docker.io")
}

/// Images that only Docker Hub has: `mirror.gcr.io` serves only images it
/// caches already and answers `429` for the rest. Each needs its reason;
/// the reference must say `docker.io/` so it reads as the exception it is.
const ONLY_ON_DOCKER_HUB: [(&str, &str); 1] = [(
    "docker.io/pgducklake/pgducklake:",
    "the BI warehouse (compose.bi.yaml); not on mirror.gcr.io (429 on 2026-12-16) nor on ghcr.io",
)];

#[test]
fn no_image_is_pulled_from_docker_hub() {
    let mut hub = Vec::new();
    let mut seen = 0;
    for file in sources() {
        for reference in references(&read(&file)) {
            seen += 1;
            let excepted = ONLY_ON_DOCKER_HUB
                .iter()
                .any(|(prefix, reason)| !reason.is_empty() && reference.starts_with(prefix));
            if from_docker_hub(&reference) && !excepted {
                hub.push(format!("{file}: {reference}"));
            }
        }
    }
    assert!(
        seen >= 10,
        "the scan found only {seen} image references; the parser lost them"
    );
    assert!(
        hub.is_empty(),
        "images from Docker Hub; pull them through mirror.gcr.io/library/<name> \
         (mirror.gcr.io/<owner>/<name>) or the publisher's registry: {hub:#?}"
    );
}

/// `docker/setup-buildx-action` pulls `moby/buildkit` from Docker Hub
/// unless `driver-opts` names another image (found when the first fix
/// still failed the job "Image").
#[test]
fn buildx_names_its_buildkit_image() {
    for file in sources() {
        let text = read(&file);
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            if line.contains("uses: docker/setup-buildx-action@") {
                let named = lines
                    .iter()
                    .skip(at + 1)
                    .take(4)
                    .any(|next| next.trim().starts_with("driver-opts: image="));
                assert!(
                    named,
                    "{file}:{}: setup-buildx-action without `driver-opts: image=...`",
                    at + 1
                );
            }
        }
    }
}

#[test]
fn the_scan_finds_every_kind_of_reference() {
    let text = "# syntax=docker/dockerfile:1\ndriver-opts: image=moby/buildkit:1\nservices:\n  db:\n    image: postgres:18\n  app:\n    image: ${ULB_IMAGE:-x:local}\n\
                FROM node:24 AS client\nFROM client\nFROM scratch\n\
                run: docker run --rm -v \"$PWD:/w\" --network n hadolint/hadolint:v2 x\n\
                run: docker run --rm \"$image\" list\n";
    assert_eq!(
        references(text),
        [
            "docker/dockerfile:1",
            "moby/buildkit:1",
            "postgres:18",
            "node:24",
            "hadolint/hadolint:v2"
        ]
    );
    for hub in [
        "postgres:18",
        "library/postgres",
        "docker.io/library/postgres:18",
        "zricethezav/gitleaks:v8",
    ] {
        assert!(from_docker_hub(hub), "{hub}");
    }
    for other in [
        "mirror.gcr.io/library/postgres:18",
        "ghcr.io/gitleaks/gitleaks:v8",
        "localhost:5000/x",
        "localhost/x",
    ] {
        assert!(!from_docker_hub(other), "{other}");
    }
}

/// Only the project's own images are published to its ghcr.io namespace.
/// Third-party images stay at their publisher (or `mirror.gcr.io`): copying
/// them into `ghcr.io/ulb-better-erp/` makes the project the distributor of
/// code it did not build (owner decision 2026-12-18 after PR 718, which
/// mirrored eleven foreign images there and was reverted).
const OWN_IMAGES: [&str; 1] = ["ulb-better-erp"];

/// Tools that copy an image between registries.
const COPY_TOOLS: [&str; 5] = [
    "crane copy",
    "crane cp ",
    "skopeo copy",
    "regctl image copy",
    "imagetools create",
];

/// Does a line copy an image between registries with a source or target
/// other than the project's own image (`$IMAGE`, `ghcr.io/ulb-better-erp/ulb-better-erp`)?
/// Retagging the own image (`imagetools create -t "$IMAGE:main" "$IMAGE:sha-..."`) is fine.
fn copies_foreign_image(line: &str) -> bool {
    let Some(tool) = COPY_TOOLS.iter().find(|tool| line.contains(*tool)) else {
        return false;
    };
    let after = line.split_once(tool).map_or("", |(_, rest)| rest);
    after
        .split_whitespace()
        .map(|word| word.trim_matches(['"', '\'']))
        .filter(|word| !word.starts_with('-') && !word.is_empty())
        .any(|word| {
            !(word.starts_with("$IMAGE")
                || word.starts_with("${IMAGE")
                || word.starts_with("ghcr.io/ulb-better-erp/ulb-better-erp"))
        })
}

#[test]
fn copying_finds_foreign_images_only() {
    for foreign in [
        "crane copy \"$name@$digest\" \"$target\"",
        "skopeo copy --all docker://mirror.gcr.io/library/postgres:18 docker://ghcr.io/x/y:18",
        "docker buildx imagetools create -t ghcr.io/ulb-better-erp/ulb-better-erp:pg postgres:18",
    ] {
        assert!(copies_foreign_image(foreign), "{foreign}");
    }
    for own in [
        "docker buildx imagetools create -t \"$IMAGE:main\" \"$IMAGE:sha-$SHA\"",
        "docker run --rm ghcr.io/hadolint/hadolint:v2 hadolint",
    ] {
        assert!(!copies_foreign_image(own), "{own}");
    }
}

#[test]
fn only_own_images_live_under_the_projects_ghcr_namespace() {
    let mut files = sources();
    let root = env!("CARGO_MANIFEST_DIR");
    for dir in ["deploy", ".github/scripts"] {
        let Ok(entries) = std::fs::read_dir(format!("{root}/{dir}")) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                for inner in std::fs::read_dir(&path).unwrap().flatten() {
                    files.push(format!(
                        "{dir}/{}/{}",
                        entry.file_name().to_string_lossy(),
                        inner.file_name().to_string_lossy()
                    ));
                }
            } else {
                files.push(format!("{dir}/{}", entry.file_name().to_string_lossy()));
            }
        }
    }
    let mut foreign = Vec::new();
    for file in files {
        let Ok(text) = std::fs::read_to_string(format!("{root}/{file}")) else {
            continue;
        };
        for (at, line) in text.lines().enumerate() {
            for (start, _) in line.match_indices("ghcr.io/ulb-better-erp/") {
                let rest = &line[start + "ghcr.io/ulb-better-erp/".len()..];
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
                    .collect();
                if !OWN_IMAGES.contains(&name.as_str()) {
                    foreign.push(format!("{file}:{}: ghcr.io/ulb-better-erp/{name}", at + 1));
                }
            }
            if file.starts_with(".github/") && copies_foreign_image(line) {
                foreign.push(format!(
                    "{file}:{}: copies an image between registries: {}",
                    at + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        foreign.is_empty(),
        "only the project's own images ({OWN_IMAGES:?}) belong under ghcr.io/ulb-better-erp; \
         third-party images stay at their publisher: {foreign:#?}"
    );
}
