use super::*;

/// A workflow made of the YAML `jobs` (each job indented by two spaces).
fn workflow(jobs: &str) -> String {
    format!("name: T\non: push\npermissions:\n  contents: read\njobs:\n{jobs}")
}

fn findings(jobs: &str) -> Vec<String> {
    check("w.yml", &workflow(jobs))
}

fn assert_flags(jobs: &str, part: &str) {
    let problems = findings(jobs);
    assert!(
        problems.iter().any(|problem| problem.contains(part)),
        "expected a finding with {part:?}, got {problems:?}"
    );
}

/// Builds and pushes with docker; hands the digest on.
const PUSH_DOCKER: &str = "  build:
    runs-on: ubuntu-latest
    permissions:
      contents: read
      packages: write
    outputs:
      digest: ${{ steps.image.outputs.digest }}
    steps:
      - name: Image
        id: image
        run: |
          docker build -t \"$IMAGE:1\" .
          docker push \"$IMAGE:1\"
";

/// Builds and pushes with docker/build-push-action.
const PUSH_ACTION: &str = "  build:
    runs-on: ubuntu-latest
    permissions:
      contents: read
      packages: write
    outputs:
      digest: ${{ steps.image.outputs.digest }}
    steps:
      - id: image
        uses: docker/build-push-action@abc # v7
        with:
          push: true
          tags: ghcr.io/o/r:sha-1
";

/// An attestation job for the image of `build`, without build code.
const ATTEST: &str = "  attest:
    needs: build
    runs-on: ubuntu-latest
    permissions:
      contents: read
      packages: write
      id-token: write
      attestations: write
      artifact-metadata: write
    steps:
      - uses: actions/attest@abc # v4
        with:
          subject-name: ghcr.io/o/r
          subject-digest: ${{ needs.build.outputs.digest }}
          push-to-registry: true
";

// Positive fixtures: must pass.

#[test]
fn a_pushed_image_attested_in_a_later_job_passes() {
    assert_eq!(findings(&format!("{PUSH_DOCKER}{ATTEST}")), Vec::<String>::new());
    assert_eq!(findings(&format!("{PUSH_ACTION}{ATTEST}")), Vec::<String>::new());
}

#[test]
fn an_attestation_two_jobs_later_passes() {
    let middle = "  scan:\n    needs: [build]\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo scan\n";
    let attest = ATTEST.replace("needs: build", "needs: [scan]");
    assert_eq!(
        findings(&format!("{PUSH_DOCKER}{middle}{attest}")),
        Vec::<String>::new()
    );
}

#[test]
fn the_older_action_name_counts_as_an_attestation() {
    let attest = ATTEST.replace("actions/attest@", "actions/attest-build-provenance@");
    assert_eq!(findings(&format!("{PUSH_DOCKER}{attest}")), Vec::<String>::new());
}

#[test]
fn a_build_without_push_needs_no_attestation() {
    let build = PUSH_ACTION.replace("push: true", "push: false");
    assert_eq!(findings(&build), Vec::<String>::new());
    let local = PUSH_DOCKER.replace("docker push \"$IMAGE:1\"\n", "docker save \"$IMAGE:1\" -o i.tar\n");
    assert_eq!(findings(&local), Vec::<String>::new());
}

#[test]
fn a_retag_of_an_existing_digest_needs_no_attestation() {
    // `imagetools create` points a tag at an image that exists already.
    let job = "  move:\n    runs-on: ubuntu-latest\n    permissions:\n      packages: write\n    steps:\n      - run: docker buildx imagetools create -t \"$IMAGE:main\" \"$IMAGE:sha-1\"\n";
    assert_eq!(findings(job), Vec::<String>::new());
}

#[test]
fn comment_lines_push_nothing() {
    let job = "  doc:\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          # docker push \"$IMAGE:1\" happens in release.yml\n          echo ok\n";
    assert_eq!(findings(job), Vec::<String>::new());
}

// The class of error: an image reaches the registry without a signed
// provenance attestation (issue #594).

#[test]
fn a_push_without_attestation_is_found() {
    assert_flags(PUSH_DOCKER, "pushes an image without an attestation");
    assert_flags(PUSH_ACTION, "pushes an image without an attestation");
}

#[test]
fn a_buildx_push_is_seen() {
    let job = PUSH_DOCKER.replace(
        "docker build -t \"$IMAGE:1\" .\n          docker push \"$IMAGE:1\"",
        "docker buildx build --push -t \"$IMAGE:1\" .",
    );
    assert_flags(&job, "pushes an image without an attestation");
}

#[test]
fn an_attestation_in_an_unrelated_job_does_not_count() {
    // The attestation must run after the push: its job needs the pushing job.
    let attest = ATTEST.replace("    needs: build\n", "");
    assert_flags(
        &format!("{PUSH_DOCKER}{attest}"),
        "pushes an image without an attestation",
    );
}

#[test]
fn an_attestation_kept_out_of_the_registry_does_not_count() {
    let attest = ATTEST.replace("          push-to-registry: true\n", "");
    assert_flags(
        &format!("{PUSH_DOCKER}{attest}"),
        "pushes an image without an attestation",
    );
    let attest = ATTEST.replace("push-to-registry: true", "push-to-registry: false");
    assert_flags(
        &format!("{PUSH_DOCKER}{attest}"),
        "pushes an image without an attestation",
    );
}

#[test]
fn an_attestation_without_digest_does_not_count() {
    let attest = ATTEST.replace("          subject-digest: ${{ needs.build.outputs.digest }}\n", "");
    assert_flags(
        &format!("{PUSH_DOCKER}{attest}"),
        "pushes an image without an attestation",
    );
}

#[test]
fn an_attestation_job_without_its_permissions_is_found() {
    for permission in ["      id-token: write\n", "      attestations: write\n"] {
        let attest = ATTEST.replace(permission, "");
        assert_flags(&format!("{PUSH_DOCKER}{attest}"), permission.trim());
    }
    let attest = ATTEST.replace("id-token: write", "id-token: read");
    assert_flags(&format!("{PUSH_DOCKER}{attest}"), "id-token: write");
}

// OIDC tokens sign attestations: no build code may reach them (as #593 for
// the app token).

#[test]
fn build_code_in_a_job_with_id_token_is_found() {
    let attest = format!("{ATTEST}      - run: cargo xtask release-notes 1 > notes.md\n");
    assert_flags(
        &format!("{PUSH_DOCKER}{attest}"),
        "runs `cargo` in a job with `id-token: write`",
    );
    let attest = format!("{ATTEST}      - uses: docker/build-push-action@abc\n");
    assert_flags(&format!("{PUSH_DOCKER}{attest}"), "docker/build-push-action");
}

#[test]
fn attesting_in_the_building_job_is_found() {
    // Same job: the build and the OIDC token meet.
    let job = PUSH_ACTION.replace(
        "      packages: write\n",
        "      packages: write\n      id-token: write\n      attestations: write\n",
    ) + "      - uses: actions/attest@abc\n        with:\n          subject-name: ghcr.io/o/r\n          subject-digest: ${{ steps.image.outputs.digest }}\n          push-to-registry: true\n";
    assert_flags(&job, "in a job with `id-token: write`");
}

#[test]
fn id_token_for_every_job_counts_too() {
    let text = String::from(
        "name: T\non: push\npermissions:\n  contents: read\n  id-token: write\njobs:\n  b:\n    runs-on: ubuntu-latest\n    steps:\n      - run: npm ci\n",
    );
    let problems = check("w.yml", &text);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("runs `npm` in a job with `id-token: write`")),
        "{problems:?}"
    );
    // A job that sets its own permissions does not get the workflow's.
    let text = text.replace(
        "    runs-on: ubuntu-latest\n",
        "    runs-on: ubuntu-latest\n    permissions:\n      contents: read\n",
    );
    assert_eq!(check("w.yml", &text), Vec::<String>::new());
}

// Files of a GitHub release are attested too.

const RELEASE: &str = "  release:
    needs: build
    runs-on: ubuntu-latest
    steps:
      - run: gh release create \"$VERSION\" --notes-file notes.md a.json b.json
";

const ATTEST_FILES: &str = "  attest:
    needs: build
    runs-on: ubuntu-latest
    permissions:
      id-token: write
      attestations: write
    steps:
      - uses: actions/attest@abc
        with:
          subject-path: |
            a.json
            b.json
";

#[test]
fn release_files_attested_before_the_release_pass() {
    let build = "  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo build\n";
    let release = RELEASE.replace("needs: build", "needs: [build, attest]");
    assert_eq!(
        findings(&format!("{build}{ATTEST_FILES}{release}")),
        Vec::<String>::new()
    );
}

#[test]
fn release_files_without_attestation_are_found() {
    let build = "  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo build\n";
    assert_flags(
        &format!("{build}{RELEASE}"),
        "creates a GitHub release before its files are attested",
    );
    // The attestation exists but runs after or beside the release.
    assert_flags(
        &format!("{build}{ATTEST_FILES}{RELEASE}"),
        "creates a GitHub release before its files are attested",
    );
}

#[test]
fn a_release_without_files_needs_no_file_attestation() {
    let job = "  r:\n    runs-on: ubuntu-latest\n    steps:\n      - run: gh release create \"$V\" --notes-file notes.md --title \"$V\"\n";
    assert_eq!(findings(job), Vec::<String>::new());
}

#[test]
fn needs_cycles_and_unknown_jobs_do_not_hang() {
    let jobs = "  a:\n    needs: [b, ghost]\n    runs-on: x\n    steps:\n      - run: docker push \"$I:1\"\n  b:\n    needs: a\n    runs-on: x\n    steps:\n      - run: echo\n";
    assert_flags(jobs, "pushes an image without an attestation");
}

#[test]
fn invalid_yaml_is_a_finding() {
    let problems = check("w.yml", "jobs: [");
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("w.yml: not valid YAML"), "{problems:?}");
}

#[test]
fn findings_name_file_and_job() {
    let problems = findings(PUSH_DOCKER);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].starts_with("w.yml: job `build`: "), "{problems:?}");
}

#[test]
fn check_dir_reads_yml_and_yaml_and_nothing_else() {
    let dir = std::env::temp_dir().join(format!("workflow-images-dir-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let bad = workflow(PUSH_DOCKER);
    for name in ["a.yml", "b.yaml", "c.txt", "d.yml.bak"] {
        std::fs::write(dir.join(name), &bad).unwrap();
    }
    let problems = check_dir(&dir);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(problems.len(), 2, "{problems:?}");
    assert!(problems[0].starts_with("a.yml: "), "{problems:?}");
    assert!(problems[1].starts_with("b.yaml: "), "{problems:?}");
}

#[test]
fn the_repository_workflows_pass_and_the_detector_sees_their_pushes() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    assert_eq!(check_dir(&dir), Vec::<String>::new());
    // Keeps the detector honest: both image workflows push and are seen.
    for name in ["release.yml", "preview.yml"] {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        let text = text.replace("push-to-registry: true", "push-to-registry: false");
        let problems = check(name, &text);
        assert!(
            problems
                .iter()
                .any(|problem| problem.contains("pushes an image without an attestation")),
            "{name}: {problems:?}"
        );
    }
}

// Final review (#594): easy ways around the check.

#[test]
fn a_push_by_expression_or_registry_output_is_seen() {
    for push in [
        "push: ${{ github.event_name != 'pull_request' }}",
        "push: \"true\"",
        "outputs: type=registry",
        "outputs: type=image,name=ghcr.io/o/r,push=true",
    ] {
        let job = PUSH_ACTION.replace("push: true", push);
        assert_flags(&job, "pushes an image without an attestation");
    }
}

#[test]
fn other_push_commands_are_seen() {
    for command in [
        "docker image push \"$IMAGE:1\"",
        "docker buildx build --push=true -t \"$IMAGE:1\" .",
        "docker buildx build --output type=registry -t \"$IMAGE:1\" .",
        "podman push \"$IMAGE:1\"",
        "buildah push \"$IMAGE:1\"",
    ] {
        let job = PUSH_DOCKER.replace("docker push \"$IMAGE:1\"", command);
        assert_flags(&job, "pushes an image without an attestation");
    }
}

#[test]
fn files_uploaded_to_a_release_later_are_found() {
    let build = "  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo build\n";
    let upload = "  release:\n    needs: build\n    runs-on: ubuntu-latest\n    steps:\n      - run: |\n          gh release create \"$V\" --notes-file notes.md\n          gh release upload \"$V\" a.json\n";
    assert_flags(
        &format!("{build}{upload}"),
        "creates a GitHub release before its files are attested",
    );
    let action = "  release:\n    needs: build\n    runs-on: ubuntu-latest\n    steps:\n      - uses: softprops/action-gh-release@abc\n        with:\n          files: a.json\n";
    assert_flags(
        &format!("{build}{action}"),
        "creates a GitHub release before its files are attested",
    );
}

#[test]
fn quoted_words_of_a_release_are_one_argument() {
    let job = "  r:\n    runs-on: ubuntu-latest\n    steps:\n      - run: gh release create \"$V\" --notes-file notes.md --title \"Release $V\" --notes 'two words'\n";
    assert_eq!(findings(job), Vec::<String>::new());
}

#[test]
fn a_reusable_workflow_or_container_with_id_token_is_found() {
    let call = "  call:\n    permissions:\n      id-token: write\n    uses: ./.github/workflows/build.yml\n";
    assert_flags(call, "with `id-token: write`");
    let container = "  c:\n    runs-on: ubuntu-latest\n    container: node:24\n    permissions:\n      id-token: write\n    steps:\n      - run: echo hi\n";
    assert_flags(container, "with `id-token: write`");
}

// Edges found by the changed-line mutants.

#[test]
fn an_image_attestation_does_not_cover_release_files() {
    let build = "  build:\n    runs-on: ubuntu-latest\n    steps:\n      - run: echo build\n";
    let attest = "  attest:\n    needs: build\n    runs-on: ubuntu-latest\n    permissions:\n      id-token: write\n      attestations: write\n    steps:\n      - uses: actions/attest@abc\n        with:\n          subject-name: ghcr.io/o/r\n          subject-digest: sha256:1\n";
    let files = "      - uses: actions/upload-artifact@abc\n        with:\n          subject-path: a.json\n";
    let release = RELEASE.replace("needs: build", "needs: [build, attest]");
    assert_flags(
        &format!("{build}{attest}{files}{release}"),
        "creates a GitHub release before its files are attested",
    );
}

#[test]
fn write_all_gives_the_signing_permissions_and_read_all_does_not() {
    let jobs = ATTEST.replace(
        "    permissions:\n      contents: read\n      packages: write\n      id-token: write\n      attestations: write\n      artifact-metadata: write\n",
        "    permissions: write-all\n",
    );
    assert_eq!(findings(&format!("{PUSH_DOCKER}{jobs}")), Vec::<String>::new());
    let jobs = jobs.replace("write-all", "read-all");
    assert_flags(&format!("{PUSH_DOCKER}{jobs}"), "id-token: write");
}

#[test]
fn push_false_pushes_nothing() {
    let job = PUSH_DOCKER.replace(
        "docker build -t \"$IMAGE:1\" .\n          docker push \"$IMAGE:1\"",
        "docker buildx build --push=false -t \"$IMAGE:1\" .",
    );
    assert_eq!(findings(&job), Vec::<String>::new());
}

#[test]
fn a_release_action_without_files_needs_no_file_attestation() {
    let job = "  r:\n    runs-on: ubuntu-latest\n    steps:\n      - uses: softprops/action-gh-release@abc\n        with:\n          tag_name: v1\n";
    assert_eq!(findings(job), Vec::<String>::new());
}
