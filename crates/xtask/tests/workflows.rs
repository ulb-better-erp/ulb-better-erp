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

// Issue #592: a release only through `cargo xtask release-gate`.

/// The steps of one job of a workflow: the text from `\n    <job>:` to the
/// next job, split at each `- ` step marker.
fn job_steps(workflow: &str, job: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.github/workflows")
        .join(workflow);
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{workflow}: {error}"));
    let start = text
        .find(&format!("\n    {job}:\n"))
        .unwrap_or_else(|| panic!("{workflow} has job {job}"));
    let rest = &text[start + job.len() + 7..];
    // The next job starts at four spaces of indentation.
    let end = rest
        .match_indices("\n    ")
        .find(|(index, _)| {
            rest[index + 5..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
        })
        .map_or(rest.len(), |(index, _)| index);
    rest[..end]
        .split("\n            - ")
        .skip(1)
        .map(str::to_owned)
        .collect()
}

/// The header of a job: its text before `steps:`.
fn job_header(workflow: &str, job: &str) -> String {
    let block = job_block(workflow, job);
    block.split("\n        steps:").next().unwrap_or("").to_owned()
}

/// The text of one job of a workflow, from its name to the next job.
fn job_block(workflow: &str, job: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../.github/workflows")
        .join(workflow);
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{workflow}: {error}"));
    let start = text
        .find(&format!("\n    {job}:\n"))
        .unwrap_or_else(|| panic!("{workflow} has job {job}"));
    let rest = &text[start + 1..];
    let end = rest
        .match_indices("\n    ")
        .skip(1)
        .find(|(index, _)| {
            rest[index + 5..]
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
        })
        .map_or(rest.len(), |(index, _)| index);
    rest[..end].to_owned()
}

/// The `if:` line of a step, trimmed; empty when it has none.
fn step_if(step: &str) -> String {
    step.lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("if:"))
        .unwrap_or("")
        .trim()
        .to_owned()
}

/// Whether a step pushes, tags or releases something.
fn publishes(step: &str) -> bool {
    [
        "docker push",
        "docker tag",
        "docker login",
        "imagetools create",
        "git push",
        "git/refs",
        "gh release",
        "git tag",
    ]
    .iter()
    .any(|verb| step.contains(verb))
}

#[test]
fn the_publish_job_runs_the_release_gate_before_the_image() {
    let steps = job_steps("release.yml", "publish");
    let gate = steps
        .iter()
        .position(|step| step.contains("cargo xtask release-gate"))
        .expect("publish calls cargo xtask release-gate");
    let image = steps
        .iter()
        .position(|step| step.starts_with("name: Image"))
        .expect("publish has the step Image");
    assert!(gate < image, "release-gate is step {gate}, Image is step {image}");
    let text = &steps[gate];
    for flag in ["--version", "--branch", "--nightly"] {
        assert!(text.contains(flag), "release-gate gets {flag}: {text}");
    }
    assert!(!text.contains("continue-on-error"), "{text}");
    assert!(!text.contains("|| true"), "{text}");
}

#[test]
fn every_publishing_step_waits_for_the_release_gate() {
    let steps = job_steps("release.yml", "publish");
    let gate = steps
        .iter()
        .find(|step| step.contains("cargo xtask release-gate"))
        .expect("publish calls cargo xtask release-gate");
    let id = gate
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("id:"))
        .map(str::trim)
        .expect("the release-gate step has an id");
    let output = format!("steps.{id}.outputs.");
    let publishing: Vec<&String> = steps.iter().filter(|step| publishes(step)).collect();
    assert!(!publishing.is_empty(), "the detector sees the image: {publishing:#?}");
    let unguarded: Vec<String> = publishing
        .iter()
        .filter(|step| !step_if(step).contains(&output))
        .map(|step| step.lines().next().unwrap_or("").to_owned())
        .collect();
    assert_eq!(unguarded, Vec::<String>::new(), "steps that publish without {output}");
    the_release_job_waits_for_the_gate(&output);
}

/// The tag and the release run in the job `release`, after `publish`.
fn the_release_job_waits_for_the_gate(output: &str) {
    // it needs `publish`, runs only when the gate's version output is set,
    // and that output is the gate step's.
    let outputs = job_header("release.yml", "publish");
    assert!(
        outputs
            .lines()
            .map(str::trim)
            .any(|line| line == format!("version: ${{{{ {output}version }}}}")),
        "the publish job hands the gate's version on: {outputs}"
    );
    let release = job_header("release.yml", "release");
    let header_line = |key: &str| {
        release
            .lines()
            .map(str::trim)
            .find_map(|line| line.strip_prefix(key))
            .map(|value| value.trim().to_owned())
    };
    assert_eq!(
        header_line("needs:").as_deref(),
        Some("[publish, attest]"),
        "release needs exactly publish and attest"
    );
    assert_eq!(
        header_line("if:").as_deref(),
        Some("needs.publish.outputs.version != ''"),
        "release runs only for the gate's version, with no other condition"
    );
    let tagging: Vec<String> = job_steps("release.yml", "release")
        .into_iter()
        .filter(|step| publishes(step))
        .collect();
    assert!(!tagging.is_empty(), "the detector sees the tag: {tagging:#?}");
}

#[test]
fn the_publish_job_no_longer_releases_on_a_version_diff_alone() {
    // The old trigger: any commit on main whose HEAD^..HEAD touched VERSION.
    for step in job_steps("release.yml", "publish") {
        if step.contains("git diff --name-only HEAD^ HEAD") {
            assert!(
                step.contains("cargo xtask release-gate"),
                "a VERSION diff alone decides nothing: {step}"
            );
        }
    }
}

#[test]
fn the_docs_job_refuses_version_changes_outside_a_release_branch() {
    let steps = job_steps("ci.yml", "docs");
    // Keeps the step reader honest: it sees the docs job's existing checks.
    assert!(
        steps.iter().any(|step| step.contains("cargo xtask check-changes")),
        "{steps:#?}"
    );
    assert!(
        steps.iter().any(|step| step.contains("cargo xtask version-change")),
        "ci.yml docs calls cargo xtask version-change"
    );
}

// Issue #594: a release version names one image for good.

#[test]
fn the_release_never_overwrites_a_version_tag_of_the_image() {
    let steps = job_steps("release.yml", "publish");
    let image = steps
        .iter()
        .find(|step| step.starts_with("name: Image"))
        .expect("publish has the step Image");
    let push = image
        .find("docker push \"$IMAGE:$VERSION\"")
        .expect("Image pushes $IMAGE:$VERSION");
    let probe = image
        .find("docker manifest inspect \"$IMAGE:$VERSION\"")
        .expect("Image looks for an existing $IMAGE:$VERSION");
    assert!(probe < push, "the lookup comes before the push: {image}");
    // The lookup stops the job when the tag exists.
    let branch = &image[probe..push];
    assert!(
        branch.contains("exit 1"),
        "an existing version tag stops the release: {branch}"
    );
}

#[test]
fn the_release_notes_name_the_image_by_digest() {
    let steps = job_steps("release.yml", "publish");
    let notes = steps
        .iter()
        .find(|step| step.contains("cargo xtask release-notes"))
        .expect("publish writes the release notes");
    assert!(
        notes.contains("$IMAGE:$VERSION@$DIGEST"),
        "the notes give the image as <tag>@<digest>: {notes}"
    );
    let digest_env = notes
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("DIGEST:"))
        .expect("the notes step gets DIGEST through env");
    assert!(digest_env.contains("outputs.digest"), "{digest_env}");
}

// Issue #592 (rest): the release pull request's author is the release app,
// only the release app creates release/** branches, and the version check
// also runs in the merge queue.

#[test]
fn the_release_gate_gets_the_pull_request_author_and_the_minted_app() {
    let steps = job_steps("release.yml", "publish");
    let gate = steps
        .iter()
        .find(|step| step.contains("cargo xtask release-gate"))
        .expect("publish calls cargo xtask release-gate");
    for flag in ["--author", "--app"] {
        assert!(gate.contains(flag), "release-gate gets {flag}: {gate}");
    }
    // The app slug comes from the output of a job that publish needs (#593:
    // a job that mints an app token runs no build code, and publish runs
    // cargo and docker build).
    let (job, output) = release_app_source(gate);
    assert_release_app_job(&job, &output);
    // The author is the merged pull request's opener from the API, never the
    // actor of the push or of the workflow run (who merged or re-ran it).
    assert!(gate.contains(".user.login"), "{gate}");
    for actor in [
        "github.actor",
        "triggering_actor",
        "workflow_run.actor",
        "head_commit.author",
    ] {
        assert!(!gate.contains(actor), "the author is not {actor}: {gate}");
    }
    // The gate never sees a token output, of any step or job.
    assert!(
        !gate.contains("outputs.token"),
        "the gate never sees the identity token: {gate}"
    );
}

/// The job and output whose value the release gate passes to `--app`; the
/// job is one that `publish` needs.
fn release_app_source(gate: &str) -> (String, String) {
    let header = job_header("release.yml", "publish");
    let needs: Vec<String> = header
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("needs:"))
        .unwrap_or_else(|| panic!("publish needs the job that mints the release app token"))
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(str::trim)
        .filter(|job| !job.is_empty())
        .map(str::to_owned)
        .collect();
    let (job, output) = needs
        .into_iter()
        .find_map(|job| {
            let prefix = format!("needs.{job}.outputs.");
            let start = gate.find(&prefix)? + prefix.len();
            let name: String = gate[start..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            Some((job, name))
        })
        .unwrap_or_else(|| panic!("the gate reads the app slug from a job that publish needs"));
    // And that output is what --app gets.
    let variable = gate
        .lines()
        .map(str::trim)
        .find(|line| line.contains(&format!("needs.{job}.outputs.{output}")))
        .and_then(|line| line.split_once(':'))
        .map_or_else(
            || panic!("the gate passes the job output in an env variable"),
            |(name, _)| name.trim(),
        );
    assert!(
        gate.contains(&format!("--app \"${variable}\"")),
        "--app gets ${variable}: {gate}"
    );
    (job, output)
}

/// `output` of `job` is the app slug of a metadata-only token minted for
/// the release app, and the job runs no build code.
fn assert_release_app_job(job: &str, output: &str) {
    let identity_job = job_block("release.yml", job);
    let identity_steps = job_steps("release.yml", job);
    let identity = identity_steps
        .iter()
        .find(|step| step.contains("actions/create-github-app-token"))
        .unwrap_or_else(|| panic!("job {job} mints the release app token"));
    let id = identity
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("id:"))
        .map_or_else(|| panic!("the identity token step has an id"), str::trim);
    // The output is the app slug of the token step, never the token.
    let mapping = identity_job
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix(&format!("{output}:")))
        .map_or_else(
            || panic!("job {job} declares output {output}: {identity_job}"),
            str::trim,
        );
    assert_eq!(
        mapping,
        format!("${{{{ steps.{id}.outputs.app-slug }}}}"),
        "output {output} of job {job} is the app slug of step {id}"
    );
    assert!(
        !identity_job.contains(&format!("steps.{id}.outputs.token")),
        "job {job} never passes on the identity token: {identity_job}"
    );
    let permissions: Vec<&str> = identity
        .lines()
        .map(str::trim)
        .filter(|line| line.starts_with("permission-"))
        .collect();
    assert_eq!(permissions, vec!["permission-metadata: read"], "{identity}");
    // Minted for the release app, not for whatever app a secret happens to name.
    assert!(identity.contains("vars.RELEASE_APP_ID"), "{identity}");
    // The job holding the token runs no build code.
    for build in ["cargo", "docker build", "npm", "make"] {
        assert!(
            !identity_job.contains(build),
            "job {job} mints the token and runs no {build}: {identity_job}"
        );
    }
}

#[test]
fn the_version_change_check_also_runs_in_the_merge_queue() {
    let steps = job_steps("ci.yml", "docs");
    let step = steps
        .iter()
        .find(|step| step.contains("cargo xtask version-change"))
        .expect("ci.yml docs calls cargo xtask version-change");
    let condition = step_if(step);
    // Names both events and excludes neither; a push to main or a manual run
    // has no pull request to read.
    for event in ["'pull_request'", "'merge_group'"] {
        assert!(condition.contains(event), "runs for {event}: if: {condition}");
        assert!(
            !condition.contains(&format!("!= {event}")),
            "does not skip {event}: if: {condition}"
        );
    }
    assert!(!condition.contains("&&"), "nothing else narrows it: if: {condition}");
    // The merge queue's head ref is gh-readonly-queue/...: the pull request's
    // head branch and author are read live from the API.
    assert!(step.contains("merge_group"), "{step}");
    assert!(step.contains(".user.login"), "{step}");
    assert!(step.contains(".head.ref"), "{step}");
}

/// Every branch prefix that a gate trusts by name keeps a ruleset that lets
/// only its bypass actors create such a branch; for release/** that is the
/// release app alone.
#[test]
fn branches_a_gate_trusts_by_name_are_created_only_by_their_bypass_actors() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/rulesets");
    let rulesets: Vec<serde_json::Value> = fs::read_dir(&folder)
        .expect("ruleset folder")
        .map(|entry| entry.expect("entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .map(|path| serde_json::from_str(&fs::read_to_string(&path).expect("ruleset")).expect("json"))
        .collect();
    for (pattern, only_apps) in [("refs/heads/release/**", true), ("refs/heads/hotfix/**", false)] {
        let guarding: Vec<&serde_json::Value> = rulesets
            .iter()
            .filter(|ruleset| {
                ruleset["enforcement"] == "active"
                    && ruleset["target"] == "branch"
                    && ruleset["conditions"]["ref_name"]["include"]
                        .as_array()
                        .is_some_and(|include| include.iter().any(|p| p == pattern))
                    && ruleset["rules"]
                        .as_array()
                        .is_some_and(|rules| rules.iter().any(|rule| rule["type"] == "creation"))
            })
            .collect();
        assert!(!guarding.is_empty(), "no active creation ruleset for {pattern}");
        for ruleset in guarding {
            let exclude = ruleset["conditions"]["ref_name"]["exclude"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            assert!(exclude.is_empty(), "{pattern}: no exception carved out: {exclude:?}");
            let actors = ruleset["bypass_actors"].as_array().cloned().unwrap_or_default();
            assert!(!actors.is_empty(), "{pattern}: nobody may create it");
            if only_apps {
                for actor in &actors {
                    assert_eq!(
                        actor["actor_type"], "Integration",
                        "{pattern}: only the release app, not {actor}"
                    );
                    // The release app (app id 6120753), or the placeholder that
                    // `cargo xtask rulesets` checks against RELEASE_APP_ID.
                    assert!(
                        actor["actor_id"] == 6_120_753 || actor["actor_id"] == "REPLACE_WITH_RELEASE_APP_ID",
                        "{pattern}: only the release app, not {actor}"
                    );
                }
            }
        }
    }
}

/// In a merge group of several entries, base..HEAD also holds the earlier
/// entries: the queue's version check must read the pull request's own
/// files, or a release queued ahead fails every pull request behind it.
#[test]
fn the_queue_version_check_reads_the_pull_requests_own_files() {
    let steps = job_steps("ci.yml", "docs");
    let step = steps
        .iter()
        .find(|step| step.contains("cargo xtask version-change"))
        .expect("ci.yml docs calls cargo xtask version-change");
    assert!(
        step.contains("/files?"),
        "the merge_group branch lists pulls/<n>/files: {step}"
    );
    assert!(
        step.contains("previous_filename"),
        "a renamed VERSION still counts: {step}"
    );
}
