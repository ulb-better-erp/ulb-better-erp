//! Rules for the GitHub workflows that a unit test can check.

use std::fs;
use std::path::Path;

/// Labels from the event payload are frozen when the run starts: a re-run
/// after adding a label still misses it, and a `merge_group` event has none.
/// Read them live instead (step "Labels of the pull request, read live").
#[test]
fn no_workflow_reads_labels_from_the_event_payload() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        if text.contains("pull_request.labels") {
            offenders.push(path.display().to_string());
        }
    }
    assert_eq!(offenders, Vec::<String>::new());
}

/// When main is red, its fix (a pull request labelled `blocks-ci`) must not
/// wait behind other merge-queue entries that each fail after the full CI:
/// the first job fails them within seconds (okf/ops/ci.md).
#[test]
fn the_merge_queue_lets_a_blocks_ci_fix_go_first() {
    let ci = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml"))
        .expect("ci.yml");
    let changes = ci.split("\n    docs:").next().expect("changes job before docs");
    assert!(changes.contains("name: A pull request labelled blocks-ci goes first"));
    assert!(changes.contains("if: github.event_name == 'merge_group'"));
    assert!(changes.contains("label:blocks-ci"));
    let gate = ci.split("\n    gate:").nth(1).expect("gate job");
    assert!(
        gate.contains("needs: [changes,"),
        "the gate must see the changes job fail"
    );
}

/// cargo-mutants exits with 2 for missed and 3 for timed-out mutants; both
/// are judged by the gate. A shard that accepted only 2 failed the nightly
/// run before the gate (#234). Every `cargo mutants` call hands its exit code
/// to `cargo xtask mutants-exit`, which knows every code;
/// `--list-files` mutates nothing.
#[test]
fn every_cargo_mutants_call_ends_in_mutants_exit() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let text = fs::read_to_string(&path).expect("workflow");
        // `--list-files` only lists and exits with 0.
        // `cargo-mutants mutants` is the same program started directly
        // (test selection keeps `CARGO` set that way).
        let calls = text.matches("cargo mutants ").count() + text.matches("cargo-mutants mutants ").count()
            - text.matches("cargo mutants --list-files").count();
        let handled = text.matches("|| cargo xtask mutants-exit $?").count();
        if calls != handled || text.contains("[ $? -eq") {
            offenders.push(format!(
                "{}: {calls} cargo mutants calls, {handled} end in mutants-exit",
                path.display()
            ));
        }
    }
    assert_eq!(offenders, Vec::<String>::new());
}

// Release tags of the image belong to the release alone (okf/ops/preview.md).
//
// `release.yml` pushes `ghcr.io/<repo>:<version>` and `:latest`; a preview
// server follows `:main` and `:sha-<commit>` from `preview.yml`. If any other
// workflow wrote `latest` or a version tag, a production host on `:latest`
// would silently run an unreleased main. This test reads every workflow and
// refuses such a tag outside `release.yml`, whatever the workflow is called.

/// The only workflow that may push release tags.
const RELEASE_WORKFLOW: &str = "release.yml";

/// Lines of `text` that write a release tag of the image: `:latest`, or a
/// tag built from a version (`:$VERSION`, `:${VERSION}`, `:${{ ...version... }}`).
fn release_tag_lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
        .filter(|line| {
            let lower = line.to_ascii_lowercase();
            let writes = ["docker push", "docker tag", "imagetools create", "tags:"]
                .iter()
                .any(|verb| lower.contains(verb));
            let release_tag = lower.contains(":latest")
                || lower.contains(":$version")
                || lower.contains(":${version}")
                || (lower.contains(":${{") && lower.contains("version"));
            writes && release_tag
        })
        .map(str::to_owned)
        .collect()
}

#[test]
fn only_the_release_workflow_pushes_release_tags() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut found = Vec::new();
    for entry in std::fs::read_dir(&folder).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let yaml = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("yml") || ext.eq_ignore_ascii_case("yaml"));
        if name == RELEASE_WORKFLOW || !yaml {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        found.extend(
            release_tag_lines(&text)
                .into_iter()
                .map(|line| format!("{name}: {line}")),
        );
    }
    assert!(found.is_empty(), "release tags outside {RELEASE_WORKFLOW}: {found:#?}");
}

#[test]
fn the_release_workflow_still_pushes_them() {
    // Keeps the detector honest: if it stopped seeing release.yml's own
    // tags, the test above would pass for any workflow.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    let lines = release_tag_lines(&std::fs::read_to_string(path).unwrap());
    assert!(lines.iter().any(|line| line.contains(":latest")), "{lines:?}");
    assert!(lines.iter().any(|line| line.contains("$VERSION")), "{lines:?}");
}

#[test]
fn a_release_started_again_replaces_its_open_pull_request() {
    // 2026-12-14: release/26.12.1 was open when fragments landed on main;
    // a plain push of the branch would refuse, a second pull request would
    // never merge. The release app owns the branch, so it is replaced, and
    // the open pull request is looked up before one is created.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/release.yml");
    let text = std::fs::read_to_string(path).unwrap();
    let push = text
        .lines()
        .find(|line| line.trim_start().starts_with("git push") && line.contains("$branch"))
        .expect("release.yml pushes release/<version>");
    assert!(push.contains("--force"), "{push}");
    let lookup = text
        .find("pulls?state=open")
        .expect("looks up an open release pull request");
    let create = text
        .find("-f title=\"Release $VERSION\"")
        .expect("creates the pull request");
    assert!(lookup < create, "the lookup comes before the create");
}

#[test]
fn every_way_of_writing_a_release_tag_is_seen() {
    for line in [
        "docker push \"$IMAGE:latest\"",
        "docker tag a \"$IMAGE:$VERSION\"",
        "docker push ghcr.io/o/r:${VERSION}",
        "tags: ${{ env.IMAGE }}:${{ steps.version.outputs.version }}",
        "docker buildx imagetools create -t \"$IMAGE:latest\" \"$IMAGE:sha-1\"",
    ] {
        assert_eq!(release_tag_lines(line).len(), 1, "{line}");
    }
}

#[test]
fn preview_tags_and_comments_pass() {
    for line in [
        "tags: ${{ env.IMAGE }}:sha-${{ github.event.workflow_run.head_sha }}",
        "docker buildx imagetools create -t \"$IMAGE:main\" \"$IMAGE:sha-$SHA\"",
        "# docker push \"$IMAGE:latest\" belongs to release.yml",
        "image: ghcr.io/o/r:latest",
    ] {
        assert!(release_tag_lines(line).is_empty(), "{line}");
    }
}

/// A `workflow_run` job runs with the base repository's rights; checking out
/// a ref taken from the event runs code that `CodeQL` cannot prove trusted (alert
/// "checkout of untrusted code", found in preview.yml 2026-12-10). Such a
/// workflow checks out `main` and compares. The one exception is the
/// release, which must tag exactly the commit that changed VERSION and runs
/// in the protected environment `release` (okf/ops/release.md).
#[test]
fn workflow_run_jobs_do_not_check_out_a_ref_from_the_event() {
    const EXEMPT: [&str; 1] = ["release.yml"];
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut offenders = Vec::new();
    for entry in fs::read_dir(&folder).expect("workflow folder") {
        let path = entry.expect("entry").path();
        let name = path.file_name().expect("name").to_string_lossy().into_owned();
        let text = fs::read_to_string(&path).expect("workflow");
        if EXEMPT.contains(&name.as_str()) || !text.contains("workflow_run:") {
            continue;
        }
        offenders.extend(
            text.lines()
                .map(str::trim)
                .filter(|line| line.starts_with("ref:") && line.contains("github.event."))
                .map(|line| format!("{name}: {line}")),
        );
    }
    assert_eq!(offenders, Vec::<String>::new());
}
