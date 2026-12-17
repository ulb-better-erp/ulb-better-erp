//! Every external image and every GitHub action is pinned by digest (#595).
//!
//! A tag (`postgres:18-alpine`, `actions/checkout@v7`) can be moved by its
//! owner at any time; what CI tested is then not what runs. Only a content
//! digest is immutable: `@sha256:<64 hex>` for an image, a 40-hex commit SHA
//! for an action (a trailing `# vX` comment keeps the version readable).
//!
//! The tests scan the folders, so a new Dockerfile, compose file or workflow
//! is checked without touching this file. Each rule has a small self-test of
//! its line parser with good and bad example lines, and each scan asserts a
//! minimum number of references so a parser that silently finds nothing
//! fails instead of passing.

use std::fs;
use std::path::{Path, PathBuf};

/// Folders that never hold our own build or deploy files.
const SKIPPED_FOLDERS: &[&str] = &[".git", "target", "node_modules", "vendor"];

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// All files below `folder` (skipping [`SKIPPED_FOLDERS`]) whose file name
/// satisfies `wanted`, sorted for a stable report.
fn files_named(folder: &Path, wanted: &dyn Fn(&str) -> bool) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_owned();
            if path.is_dir() {
                if !SKIPPED_FOLDERS.contains(&name.as_str()) {
                    pending.push(path);
                }
            } else if wanted(&name) {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

fn is_hex(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// True if an image reference ends in `@sha256:<64 lowercase hex>`.
fn image_is_pinned(reference: &str) -> bool {
    match reference.rsplit_once("@sha256:") {
        Some((name, digest)) => !name.is_empty() && is_hex(digest, 64),
        None => false,
    }
}

/// Strips a trailing ` # comment` and surrounding quotes from a YAML value.
fn yaml_value(raw: &str) -> &str {
    let without_comment = match raw.find(" #") {
        Some(at) => &raw[..at],
        None => raw,
    };
    without_comment.trim().trim_matches(|c| c == '"' || c == '\'')
}

/// One image or action reference a parser found: its line number, the
/// trimmed line, and whether it is pinned.
#[derive(Debug)]
struct Reference {
    line: usize,
    content: String,
    pinned: bool,
}

impl Reference {
    fn new(index: usize, line: &str, pinned: bool) -> Self {
        Self {
            line: index + 1,
            content: line.trim().to_owned(),
            pinned,
        }
    }
}

/// Line numbers of the unpinned references, for the self-tests.
fn unpinned_lines(references: &[Reference]) -> Vec<usize> {
    references.iter().filter(|r| !r.pinned).map(|r| r.line).collect()
}

/// Runs `parse` over every file, asserts that it found at least `minimum`
/// references (so a broken parser cannot pass by finding nothing), and
/// returns `path:line: content` of every unpinned one.
fn scan(files: &[PathBuf], parse: fn(&str) -> Vec<Reference>, minimum: usize) -> Vec<String> {
    let root = repo_root();
    let mut seen = 0;
    let mut offenders = Vec::new();
    for path in files {
        let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        for reference in parse(&text) {
            seen += 1;
            if !reference.pinned {
                offenders.push(format!(
                    "{}:{}: {}",
                    path.strip_prefix(&root).unwrap_or(path).display(),
                    reference.line,
                    reference.content
                ));
            }
        }
    }
    assert!(
        seen >= minimum,
        "the scan found only {seen} references (expected at least {minimum}); the parser lost them"
    );
    offenders
}

// ------------------------------------------------------------------- files

/// `Dockerfile`, `Containerfile` (also with a suffix such as
/// `Dockerfile.dev`) and `<name>.Dockerfile` / `<name>.Containerfile`.
fn is_dockerfile(name: &str) -> bool {
    ["Dockerfile", "Containerfile"]
        .iter()
        .any(|kind| name.starts_with(kind) || name.ends_with(&format!(".{kind}")))
}

#[test]
fn dockerfile_name_self_test() {
    for name in [
        "Dockerfile",
        "Dockerfile.dev",
        "Containerfile",
        "Containerfile.ci",
        "app.Dockerfile",
        "app.Containerfile",
    ] {
        assert!(is_dockerfile(name), "{name}");
    }
    for name in [
        "dockerfile.md",
        ".dockerignore",
        "compose.yaml",
        "MyDockerfile",
        "MyContainerfile",
    ] {
        assert!(!is_dockerfile(name), "{name}");
    }
}

fn is_yaml(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml"))
}

fn is_compose_file(name: &str) -> bool {
    name.starts_with("compose") && is_yaml(name)
}

fn dockerfiles() -> Vec<PathBuf> {
    files_named(&repo_root(), &is_dockerfile).unwrap_or_else(|error| panic!("repository scan: {error}"))
}

fn compose_files() -> Vec<PathBuf> {
    files_named(&repo_root(), &is_compose_file).unwrap_or_else(|error| panic!("repository scan: {error}"))
}

fn workflow_files() -> Vec<PathBuf> {
    files_named(&repo_root().join(".github/workflows"), &is_yaml)
        .unwrap_or_else(|error| panic!("workflow folder: {error}"))
}

// ---------------------------------------------------------------- Dockerfile

/// The `FROM` images of one Dockerfile. `FROM scratch` and `FROM <stage>`
/// on an earlier stage of the same file (stage names are case-insensitive)
/// are no external images and are left out.
fn dockerfile_references(text: &str) -> Vec<Reference> {
    let mut stages: Vec<String> = Vec::new();
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if !words.first().is_some_and(|w| w.eq_ignore_ascii_case("FROM")) {
            continue;
        }
        let mut rest = words[1..].iter().filter(|w| !w.starts_with("--"));
        let image = rest.next().copied().unwrap_or_default();
        let internal = image == "scratch" || stages.iter().any(|s| s.eq_ignore_ascii_case(image));
        if !internal {
            found.push(Reference::new(index, line, image_is_pinned(image)));
        }
        if let (Some(keyword), Some(name)) = (rest.next(), rest.next())
            && keyword.eq_ignore_ascii_case("AS")
        {
            stages.push((*name).to_owned());
        }
    }
    found
}

#[test]
fn dockerfile_parser_self_test() {
    let digest = "a".repeat(64);
    let good = format!(
        "FROM mirror.gcr.io/library/rust:1.99-alpine@sha256:{digest} AS server\n\
         FROM --platform=$BUILDPLATFORM node:24@sha256:{digest} as client\n\
         FROM server AS again\n\
         from client\n\
         FROM scratch\n\
         RUN echo FROM nothing\n\
         FROM node@sha256:{digest} AS Builder\n\
         FROM BUILDER\n\
         FROM builder\n"
    );
    let references = dockerfile_references(&good);
    assert_eq!(unpinned_lines(&references), Vec::<usize>::new());
    assert_eq!(references.iter().map(|r| r.line).collect::<Vec<_>>(), vec![1, 2, 7]);

    let bad = format!(
        "FROM mirror.gcr.io/library/node:24-alpine AS client\n\
         FROM alpine:3.23@sha256:{short}\n\
         FROM alpine@sha256:{upper}\n\
         FROM laterstage\n\
         FROM ${{BASE}}\n\
         FROM later AS laterstage\n\
         FROM --platform=linux/amd64 rust:1.99\n\
         FROM @sha256:{digest}\n\
         FROM alpine@sha256:{digest} foo bar\n\
         FROM bar\n",
        short = "a".repeat(63),
        upper = "A".repeat(64),
    );
    assert_eq!(
        unpinned_lines(&dockerfile_references(&bad)),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 10]
    );
}

#[test]
fn every_dockerfile_base_image_is_pinned_by_digest() {
    let offenders = scan(&dockerfiles(), dockerfile_references, 3);
    assert_eq!(offenders, Vec::<String>::new(), "base images without @sha256 digest");
}

// ------------------------------------------------------------ image: lines

/// True if `default` (of `${VAR:-default}`) is allowed: pinned by digest, or
/// our own locally built image (`name:local`, no registry path).
fn default_image_is_allowed(default: &str) -> bool {
    if image_is_pinned(default) {
        return true;
    }
    match default.strip_suffix(":local") {
        Some(name) => !name.is_empty() && !name.contains(['/', ':', '@']),
        None => false,
    }
}

/// The `image:` values of a compose file or workflow.
///
/// Left out: a YAML alias (`*name`, its anchor carries the pinned value) and
/// an empty value (a job or mapping key called `image`). A variable counts
/// as pinned only with a default that is pinned or our own local image
/// (`${ULB_IMAGE:-name:local}`).
fn image_line_references(text: &str) -> Vec<Reference> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start().trim_start_matches("- ");
        let Some(raw) = trimmed.strip_prefix("image:") else {
            continue;
        };
        let mut value = yaml_value(raw);
        if value.is_empty() || value.starts_with('*') {
            continue;
        }
        if value.starts_with('&') {
            value = value
                .split_once(char::is_whitespace)
                .map(|(_, v)| v.trim())
                .unwrap_or_default();
        }
        let pinned = if let Some(inner) = value.strip_prefix("${").and_then(|v| v.strip_suffix('}')) {
            inner
                .split_once(":-")
                .is_some_and(|(_, default)| default_image_is_allowed(default))
        } else {
            image_is_pinned(value)
        };
        found.push(Reference::new(index, line, pinned));
    }
    found
}

#[test]
fn image_line_parser_self_test() {
    let digest = "0123456789abcdef".repeat(4);
    let good = format!(
        "services:\n\
         \x20   app:\n\
         \x20       image: ${{ULB_IMAGE:-ulb-better-erp:local}}\n\
         \x20   db:\n\
         \x20       image: &db-image docker.io/pg/pg:18@sha256:{digest}\n\
         \x20   db2:\n\
         \x20       image: *db-image\n\
         \x20   proxy:\n\
         \x20       image: \"caddy:2.11@sha256:{digest}\" # 2.11\n\
         \x20   remote:\n\
         \x20       image: ${{REMOTE:-ghcr.io/x/y:1@sha256:{digest}}}\n\
         \x20   cache:\n\
         \x20       image: ${{CACHE:-redis:8-alpine@sha256:{digest}}}\n\
         jobs:\n\
         \x20   image:\n\
         \x20       name: Image\n\
         \x20   - image: redis@sha256:{digest}\n"
    );
    let references = image_line_references(&good);
    assert_eq!(unpinned_lines(&references), Vec::<usize>::new());
    assert_eq!(references.len(), 6);

    let bad = format!(
        "image: mirror.gcr.io/library/postgres:18-alpine\n\
         image: &anchor caddy:2.11\n\
         image: ${{REMOTE:-ghcr.io/x/y:1}}\n\
         image: ${{NO_DEFAULT}}\n\
         image: redis:8@sha256:{short}\n\
         - image: redis:8\n\
         image: 'ghcr.io/sockudo/sockudo:5.3.0' # pinned?\n\
         image: ${{X:-redis:8-alpine}}\n\
         image: ${{X:-:local}}\n\
         image: ${{X:-ghcr.io/x/y:local}}\n\
         image: ${{X:-redis}}\n",
        short = "a".repeat(40),
    );
    assert_eq!(
        unpinned_lines(&image_line_references(&bad)),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]
    );
}

#[test]
fn every_compose_and_workflow_image_is_pinned_by_digest() {
    let mut files = compose_files();
    files.extend(workflow_files());
    let offenders = scan(&files, image_line_references, 15);
    assert_eq!(offenders, Vec::<String>::new(), "images without @sha256 digest");
}

// ------------------------------- docker run, BuildKit image, Dockerfile syntax

/// Options of `docker run` that take the next word as their value (as in
/// `tests/image_sources.rs`).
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

/// The images named outside `image:` and `FROM`, as `tests/image_sources.rs`
/// finds them: the image of `docker run` (a variable, `$...` or `"$...`, is
/// left out: those are images the workflow builds or pins elsewhere), the
/// `BuildKit` image (`driver-opts: image=...`) and the Dockerfile frontend
/// (`# syntax=...`).
fn command_references(text: &str) -> Vec<Reference> {
    let mut found = Vec::new();
    for (index, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        let line = line.strip_prefix("- ").unwrap_or(line);
        if let Some(image) = line.strip_prefix("driver-opts: image=") {
            found.push(Reference::new(index, raw_line, image_is_pinned(yaml_value(image))));
        }
        if let Some(directive) = line.strip_prefix('#')
            && let Some((key, image)) = directive.split_once('=')
            && key.trim().eq_ignore_ascii_case("syntax")
        {
            found.push(Reference::new(index, raw_line, image_is_pinned(image.trim())));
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
                        found.push(Reference::new(index, raw_line, image_is_pinned(word)));
                    }
                    break;
                }
            }
        }
    }
    found
}

#[test]
fn command_parser_self_test() {
    let digest = "c".repeat(64);
    let good = format!(
        "# syntax=mirror.gcr.io/docker/dockerfile:1@sha256:{digest}\n\
         #syntax = docker/dockerfile:1@sha256:{digest}\n\
         \x20   driver-opts: image=mirror.gcr.io/moby/buildkit:1@sha256:{digest}\n\
         \x20   - driver-opts: image=moby/buildkit@sha256:{digest} # v1\n\
         \x20   run: docker run --rm -i ghcr.io/hadolint/hadolint:v2@sha256:{digest} hadolint - < Dockerfile\n\
         \x20   x=$(docker run --rm --network n -v \"$PWD:/w\" pg@sha256:{digest} sh -c \"$probe\")\n\
         \x20   docker run --rm \"$image\" list\n\
         \x20   docker run --rm -v \"$PWD:/work\" $TRIVY image x\n\
         # a comment = with an equals sign\n"
    );
    let references = command_references(&good);
    assert_eq!(unpinned_lines(&references), Vec::<usize>::new());
    assert_eq!(
        references.iter().map(|r| r.line).collect::<Vec<_>>(),
        vec![1, 2, 3, 4, 5, 6]
    );

    let bad = format!(
        "# syntax=docker/dockerfile:1\n\
         # Syntax=docker/dockerfile:1@sha256:{short}\n\
         driver-opts: image=mirror.gcr.io/moby/buildkit:buildx-stable-1\n\
         - driver-opts: image=moby/buildkit@sha256:{upper}\n\
         run: docker run --rm -i ghcr.io/hadolint/hadolint:v2 hadolint\n\
         x=$(docker run --rm --network n --entrypoint sh -e A=1 pg:18 -c true)\n\
         docker run --rm -v \"$PWD:/repo\" ghcr.io/gitleaks/gitleaks:v8 detect\n\
         echo ok && docker run alpine@sha256:{digest} true && docker run alpine:3 true\n\
         docker run --rm @sha256:{digest}\n",
        short = "c".repeat(63),
        upper = "C".repeat(64),
    );
    assert_eq!(
        unpinned_lines(&command_references(&bad)),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9]
    );
}

#[test]
fn every_run_buildkit_and_syntax_image_is_pinned_by_digest() {
    let mut files = dockerfiles();
    files.extend(compose_files());
    files.extend(workflow_files());
    let offenders = scan(&files, command_references, 6);
    assert_eq!(offenders, Vec::<String>::new(), "images without @sha256 digest");
}

// ------------------------------------------------------------- uses: lines

/// True if a `uses:` value is local (`./...`), a `docker://` image pinned by
/// digest, or `owner/repo[/path]@<40 hex commit SHA>`.
fn action_is_pinned(value: &str) -> bool {
    if value.starts_with("./") {
        return true;
    }
    if let Some(image) = value.strip_prefix("docker://") {
        return image_is_pinned(image);
    }
    let Some((name, reference)) = value.split_once('@') else {
        return false;
    };
    let mut parts = name.split('/');
    let owner = parts.next().unwrap_or_default();
    let repo = parts.next().unwrap_or_default();
    !owner.is_empty() && !repo.is_empty() && parts.all(|p| !p.is_empty()) && is_hex(reference, 40)
}

/// The `uses:` values of a workflow.
fn uses_line_references(text: &str) -> Vec<Reference> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start().trim_start_matches("- ");
        let Some(raw) = trimmed.strip_prefix("uses:") else {
            continue;
        };
        found.push(Reference::new(index, line, action_is_pinned(yaml_value(raw))));
    }
    found
}

#[test]
fn uses_line_parser_self_test() {
    let sha = "d1527c8f67ef9af357290475d4af4b0fab8f12e0";
    let digest = "b".repeat(64);
    let good = format!(
        "steps:\n\
         \x20   - uses: actions/checkout@{sha} # v7\n\
         \x20     uses: github/codeql-action/init@{sha}\n\
         \x20   uses: ./.github/workflows/mutation.yml\n\
         \x20   - uses: 'actions/cache@{sha}' # v4\n\
         \x20   - uses: docker://alpine:3@sha256:{digest}\n\
         \x20   - name: uses: nothing\n"
    );
    let references = uses_line_references(&good);
    assert_eq!(unpinned_lines(&references), Vec::<usize>::new());
    assert_eq!(references.len(), 5);

    let bad = format!(
        "- uses: actions/checkout@v7\n\
         - uses: actions/checkout@{short}\n\
         - uses: actions/checkout@{upper}\n\
         - uses: actions/checkout\n\
         - uses: checkout@{sha}\n\
         - uses: github/codeql-action//init@{sha}\n\
         - uses: docker://alpine:3\n\
         - uses: actions/checkout@main # {sha}\n\
         - uses: /checkout@{sha}\n\
         - uses: actions/@{sha}\n",
        short = &sha[..39],
        upper = sha.to_uppercase(),
    );
    assert_eq!(
        unpinned_lines(&uses_line_references(&bad)),
        vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
    );
}

#[test]
fn every_workflow_action_is_pinned_by_commit_sha() {
    let offenders = scan(&workflow_files(), uses_line_references, 40);
    assert_eq!(offenders, Vec::<String>::new(), "actions without 40-hex commit SHA");
}
