//! Every container image comes from ghcr.io (`okf/ops/docker.md`, "Image
//! sources"; owner rule of 2026-12-16 "Images nur von GHCR"). On
//! 2026-12-16 from about 20:15 UTC every CI pull from Docker Hub failed
//! (`429 Too Many Requests`), which failed every pull request at once.
//! Images published elsewhere are copied, digest for digest, to
//! `ghcr.io/ulb-better-erp/mirror/` from the list `.github/mirror-images.txt`
//! by the first CI job. This test reads every place that pulls an image (the
//! workflows, the Dockerfile, the Compose files), fails on a reference outside
//! ghcr.io, and keeps the mirror list and the references in step.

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

/// Where the mirror keeps its copies: `<MIRROR><path of the source without
/// its host>:<tag>`, with the source's digest (`crane copy` keeps the
/// manifest bytes; the CI step checks the digest after the copy).
const MIRROR: &str = "ghcr.io/ulb-better-erp/mirror/";

/// The list of upstream images the mirror copies (one reference with tag and
/// digest per line, `#` starts a comment). CI copies them before any job
/// pulls (`changes` job of `ci.yml`).
const MIRROR_LIST: &str = ".github/mirror-images.txt";

fn mirror_list() -> Vec<String> {
    read(MIRROR_LIST)
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default().trim().to_owned())
        .filter(|line| !line.is_empty())
        .collect()
}

/// The mirror reference of an upstream reference: its host replaced by
/// [`MIRROR`], tag and digest kept.
fn mirror_target(source: &str) -> String {
    let path = source.split_once('/').map_or(source, |(_, rest)| rest);
    format!("{MIRROR}{path}")
}

/// Is `digest` `sha256:` and 64 lower-case hex digits?
fn is_digest(digest: &str) -> bool {
    digest
        .strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')))
}

/// Does an upstream reference name a host, a tag and a digest?
fn is_mirror_source(source: &str) -> bool {
    let Some((name, digest)) = source.split_once('@') else {
        return false;
    };
    let host = name.split('/').next().unwrap_or_default();
    let tag = name.rsplit_once('/').map_or(name, |(_, last)| last);
    name.contains('/') && host.contains('.') && tag.contains(':') && is_digest(digest) && !source.starts_with(MIRROR)
}

#[test]
fn every_image_comes_from_ghcr() {
    let mut elsewhere = Vec::new();
    let mut seen = 0;
    for file in sources() {
        for reference in references(&read(&file)) {
            seen += 1;
            if !reference.starts_with("ghcr.io/") {
                elsewhere.push(format!("{file}: {reference}"));
            }
        }
    }
    assert!(
        seen >= 10,
        "the scan found only {seen} image references; the parser lost them"
    );
    assert!(
        elsewhere.is_empty(),
        "images only from ghcr.io (okf/ops/docker.md): add the upstream reference to \
         {MIRROR_LIST} and use {MIRROR}<path>:<tag>@<digest>: {elsewhere:#?}"
    );
}

#[test]
fn the_mirror_list_and_the_references_agree() {
    let list = mirror_list();
    let bad: Vec<&String> = list.iter().filter(|source| !is_mirror_source(source)).collect();
    assert!(
        bad.is_empty(),
        "{MIRROR_LIST}: each line is <host>/<path>:<tag>@sha256:<64 hex>, not the mirror itself: {bad:#?}"
    );
    let targets: Vec<String> = list.iter().map(|source| mirror_target(source)).collect();
    let mut used = vec![false; targets.len()];
    let mut missing = Vec::new();
    for file in sources() {
        for reference in references(&read(&file)) {
            if !reference.starts_with(MIRROR) {
                continue;
            }
            match targets.iter().position(|target| *target == reference) {
                Some(at) => used[at] = true,
                None => missing.push(format!("{file}: {reference}")),
            }
        }
    }
    assert!(
        missing.is_empty(),
        "mirror references without their upstream line in {MIRROR_LIST} (same path, tag and digest): {missing:#?}"
    );
    let unused: Vec<&String> = list
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|(source, _)| source)
        .collect();
    assert!(
        unused.is_empty(),
        "{MIRROR_LIST}: lines no file uses any more: {unused:#?}"
    );
}

/// The workflows, without the Compose files and the Dockerfile.
fn workflows() -> Vec<String> {
    sources()
        .into_iter()
        .filter(|file| file.starts_with(".github/workflows/"))
        .collect()
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// A service container is pulled before the first step, so `docker login`
/// cannot help: the service itself names its `credentials`.
#[test]
fn service_containers_from_the_mirror_carry_credentials() {
    for file in workflows() {
        let text = read(&file);
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            let Some(value) = line.trim().strip_prefix("image:") else {
                continue;
            };
            if !value.trim().starts_with(MIRROR) {
                continue;
            }
            let own = indent(line);
            let credentials = lines
                .iter()
                .skip(at + 1)
                .take_while(|next| next.trim().is_empty() || indent(next) >= own)
                .any(|next| indent(next) == own && next.trim() == "credentials:");
            assert!(
                credentials,
                "{file}:{}: service image from the mirror without `credentials:`",
                at + 1
            );
        }
    }
}

/// The top-level `permissions:` of a workflow, one entry per line.
fn top_permissions(text: &str) -> Vec<String> {
    text.lines()
        .skip_while(|line| *line != "permissions:")
        .skip(1)
        .take_while(|line| line.starts_with(' '))
        .map(|line| line.split('#').next().unwrap_or_default().trim().to_owned())
        .collect()
}

/// The mirror packages may be private: a workflow that pulls from the
/// mirror lets every job read packages.
#[test]
fn workflows_that_pull_from_the_mirror_may_read_packages() {
    for file in workflows() {
        let text = read(&file);
        if !text.contains(MIRROR) {
            continue;
        }
        let permissions = top_permissions(&text);
        assert!(
            permissions
                .iter()
                .any(|entry| entry == "packages: read" || entry == "packages: write"),
            "{file}: pulls from {MIRROR} but its top-level permissions lack `packages: read`: {permissions:?}"
        );
    }
}

/// Does a workflow line pull images: BuildKit (`setup-buildx-action`), a
/// `docker build` (the Dockerfile's images), `docker compose ... up|pull`
/// (the Compose files' images) or a `docker run` of a mirror image?
fn pulls(line: &str) -> bool {
    let compose = line.contains("docker compose ")
        && [" up", " pull", " run ", " create"]
            .iter()
            .any(|verb| line.contains(verb));
    line.contains("uses: docker/setup-buildx-action@")
        || line.contains("docker build ")
        || line.contains("docker buildx build ")
        || line.contains("docker pull ")
        || compose
        || ((line.contains("docker run ") || line.contains("docker create ")) && line.contains(MIRROR))
}

/// The mirror packages may be private: a job logs in to ghcr.io before its
/// first step that pulls.
#[test]
fn steps_that_pull_log_in_first() {
    for file in workflows() {
        let text = read(&file);
        let lines: Vec<&str> = text.lines().collect();
        for (at, line) in lines.iter().enumerate() {
            if line.trim_start().starts_with('#') || !pulls(line) {
                continue;
            }
            let job_start = lines[..at]
                .iter()
                .rposition(|earlier| {
                    indent(earlier) == 4 && earlier.trim_end().ends_with(':') && !earlier.trim().starts_with('#')
                })
                .unwrap_or(0);
            let logged_in = lines[job_start..at]
                .iter()
                .any(|earlier| !earlier.trim_start().starts_with('#') && earlier.contains("docker login ghcr.io"));
            assert!(
                logged_in,
                "{file}:{}: pulls images before `docker login ghcr.io` in its job: {}",
                at + 1,
                line.trim()
            );
        }
    }
}

/// The copy step in CI reads the same list and writes under the same prefix
/// this test checks against.
#[test]
fn ci_copies_the_mirror_list_before_the_jobs() {
    let ci = read(".github/workflows/ci.yml");
    let changes = ci
        .split("\n    changes:\n")
        .nth(1)
        .and_then(|rest| rest.split("\n    docs:\n").next())
        .expect("ci.yml has the job `changes` followed by `docs`");
    assert!(changes.contains(MIRROR_LIST), "the job `changes` copies {MIRROR_LIST}");
    assert!(
        changes.contains(MIRROR.trim_end_matches('/')),
        "the job `changes` copies to {MIRROR}"
    );
    assert!(
        changes.contains("\"$crane\" digest") && changes.contains("not the upstream"),
        "the copy checks that the mirror kept the upstream digest"
    );
    assert!(
        changes.contains("packages: write"),
        "the job `changes` may write the mirror packages"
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
    let digest = format!("sha256:{}", "0123456789abcdef".repeat(4));
    let source = format!("mirror.gcr.io/library/postgres:18-alpine@{digest}");
    assert!(is_mirror_source(&source));
    assert_eq!(
        mirror_target(&source),
        format!("{MIRROR}library/postgres:18-alpine@{digest}")
    );
    assert_eq!(
        mirror_target(&format!("docker.io/pgducklake/pgducklake:18@{digest}")),
        format!("{MIRROR}pgducklake/pgducklake:18@{digest}")
    );
    for bad in [
        "mirror.gcr.io/library/postgres:18-alpine".to_owned(),
        format!("postgres:18@{digest}"),
        format!("mirror.gcr.io/library/postgres@{digest}"),
        format!("mirror.gcr.io/library/postgres:18@sha256:{}", "0".repeat(63)),
        format!("{MIRROR}library/postgres:18@{digest}"),
    ] {
        assert!(!is_mirror_source(&bad), "{bad}");
    }
    let permissions =
        top_permissions("on: push\npermissions:\n    contents: read\n    packages: read # mirror\njobs:\n");
    assert_eq!(permissions, ["contents: read", "packages: read"]);
    for pulling in [
        "      - uses: docker/setup-buildx-action@abc # v4",
        "run: docker build --pull -t x .",
        "docker compose $args up -d --no-build",
        "docker compose pull",
        "docker compose $args run --rm app list",
        "docker pull ghcr.io/x/y:1",
        "docker create ghcr.io/ulb-better-erp/mirror/library/redis:8",
        "x=$(docker run --rm ghcr.io/ulb-better-erp/mirror/library/postgres:18 sh)",
    ] {
        assert!(pulls(pulling), "{pulling}");
    }
    for quiet in [
        "docker compose $args down",
        "docker compose config",
        "docker run --rm \"$image\" list",
    ] {
        assert!(!pulls(quiet), "{quiet}");
    }
}
