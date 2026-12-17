//! Checks of container images and release files in the workflows (issue #594).
//!
//! 1. A job that pushes an image (`docker push`, `docker image push`,
//!    `podman push`, `docker buildx build --push` or `--output type=registry`,
//!    `docker/build-push-action` with a `push` that is not `false` or a
//!    registry output) is covered by an
//!    attestation step (`actions/attest`) in the job itself or in a job that
//!    needs it, with a subject name, a subject digest and `push-to-registry`.
//!    A retag (`imagetools create`) pushes no new image.
//! 2. A job with an attestation step has `id-token: write` and
//!    `attestations: write`.
//! 3. A job with `id-token: write` runs no build tool and no build action: the
//!    OIDC token signs the attestation and stays out of reach of build code
//!    (as the app token of `workflow_tokens`, issue #593). Neither does it
//!    call a reusable workflow or run its steps in a `container`.
//! 4. A job that adds files to a GitHub release (`gh release create` with
//!    files, `gh release upload`, a release action with files) needs a job
//!    that attests files (`subject-path`) first.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

use crate::workflow_tokens::{action_key, build_tool, is_build_action, label, uses};

/// Actions that sign an attestation.
const ATTEST_ACTIONS: &[&str] = &[
    "actions/attest",
    "actions/attest-build-provenance",
    "actions/attest-sbom",
];

/// Actions that build and push an image when `push` is set.
const PUSH_ACTIONS: &[&str] = &["docker/build-push-action", "docker/bake-action"];

/// Command line tools that push images with a `push` subcommand or flag.
const IMAGE_TOOLS: &[&str] = &["docker", "podman", "buildah", "nerdctl"];

/// Release actions and their input that lists files.
const RELEASE_ACTIONS: &[(&str, &str)] = &[
    ("softprops/action-gh-release", "files"),
    ("ncipollo/release-action", "artifacts"),
];

/// Options of `gh release create` and `gh release upload` that take a value.
const VALUE_FLAGS: &[&str] = &[
    "--notes-file",
    "-F",
    "--notes",
    "-n",
    "--title",
    "-t",
    "--target",
    "--repo",
    "-R",
    "--discussion-category",
    "--notes-start-tag",
];

/// The jobs of a workflow by name, and its workflow-level permissions.
struct Workflow<'a> {
    jobs: BTreeMap<String, &'a Yaml>,
    permissions: &'a Yaml,
}

/// Findings of one workflow file `name` with the YAML `text`.
#[must_use]
pub fn check(name: &str, text: &str) -> Vec<String> {
    let docs = match YamlLoader::load_from_str(text) {
        Ok(docs) => docs,
        Err(error) => return vec![format!("{name}: not valid YAML: {error}")],
    };
    let Some(doc) = docs.first() else {
        return vec![];
    };
    let jobs = match &doc["jobs"] {
        Yaml::Hash(jobs) => jobs
            .iter()
            .map(|(job, body)| (job.as_str().unwrap_or("?").to_owned(), body))
            .collect(),
        _ => BTreeMap::new(),
    };
    let workflow = Workflow {
        jobs,
        permissions: &doc["permissions"],
    };
    workflow
        .jobs
        .keys()
        .flat_map(|job| workflow.check_job(job).into_iter().map(move |problem| (job, problem)))
        .map(|(job, problem)| format!("{name}: job `{job}`: {problem}"))
        .collect()
}

impl Workflow<'_> {
    /// Findings of one job, without the file and job name.
    fn check_job(&self, name: &str) -> Vec<String> {
        let job = self.jobs[name];
        let mut problems = Vec::new();
        if pushes_image(job) && !self.attested_later(name) {
            problems.push(
                "pushes an image without an attestation; attest it in a later job (`actions/attest` with \
                 `subject-name`, `subject-digest` and `push-to-registry: true`)"
                    .to_owned(),
            );
        }
        if steps(job).iter().any(is_attest) {
            problems.extend(self.missing_permissions(job));
        }
        if self.gives(job, "id-token") {
            problems.extend(build_steps(job));
            if let Some(workflow) = job["uses"].as_str() {
                problems.push(format!(
                    "calls the reusable workflow `{workflow}` with `id-token: write`; attest in a job of its own"
                ));
            }
            if !job["container"].is_badvalue() {
                problems.push(
                    "runs its steps in a `container` with `id-token: write`; attest in a job without one".to_owned(),
                );
            }
        }
        if adds_release_files(job) && !self.files_attested_before(name) {
            problems.push("creates a GitHub release before its files are attested; attest them with `actions/attest` and `subject-path` in a job it needs".to_owned());
        }
        problems
    }

    /// Whether the job or a job that needs it attests an image.
    fn attested_later(&self, name: &str) -> bool {
        let mut group = BTreeSet::from([name.to_owned()]);
        loop {
            let before = group.len();
            for (other, job) in &self.jobs {
                if needs(job).iter().any(|need| group.contains(need)) {
                    group.insert(other.clone());
                }
            }
            if group.len() == before {
                break;
            }
        }
        group
            .iter()
            .filter_map(|job| self.jobs.get(job))
            .any(|job| steps(job).iter().any(|step| is_attest(step) && attests_image(step)))
    }

    /// Whether a job that `name` needs, directly or not, attests files.
    fn files_attested_before(&self, name: &str) -> bool {
        let mut seen = BTreeSet::from([name.to_owned()]);
        let mut open = needs(self.jobs[name]);
        let mut found = false;
        while let Some(next) = open.pop() {
            let Some(job) = self.jobs.get(&next).filter(|_| seen.insert(next.clone())) else {
                continue;
            };
            found |= steps(job)
                .iter()
                .any(|step| is_attest(step) && !input(step, "subject-path").is_empty());
            open.extend(needs(job));
        }
        found
    }

    /// Findings of an attesting job without the permissions to sign.
    fn missing_permissions(&self, job: &Yaml) -> Vec<String> {
        ["id-token", "attestations"]
            .iter()
            .filter(|key| !self.gives(job, key))
            .map(|key| format!("attests, but has no `{key}: write` permission"))
            .collect()
    }

    /// Whether the effective permissions of `job` give `key: write`.
    fn gives(&self, job: &Yaml, key: &str) -> bool {
        let permissions = if job["permissions"].is_badvalue() {
            self.permissions
        } else {
            &job["permissions"]
        };
        match permissions {
            Yaml::String(text) => text.trim() == "write-all",
            Yaml::Hash(_) => permissions[key].as_str().is_some_and(|value| value.trim() == "write"),
            _ => false,
        }
    }
}

/// Findings of the build code of a job with an OIDC token.
fn build_steps(job: &Yaml) -> Vec<String> {
    let mut problems = Vec::new();
    for (index, step) in steps(job).iter().enumerate() {
        let label = label(step, index);
        if let Some(tool) = step["run"].as_str().and_then(build_tool) {
            problems.push(format!(
                "{label}: runs `{tool}` in a job with `id-token: write`; build in another job"
            ));
        }
        if let Some(action) = uses(step).filter(|action| is_build_action(&action.to_ascii_lowercase())) {
            problems.push(format!(
                "{label}: uses the build action `{action}` in a job with `id-token: write`; build in another job"
            ));
        }
    }
    problems
}

fn steps(job: &Yaml) -> &[Yaml] {
    job["steps"].as_vec().map_or(&[][..], Vec::as_slice)
}

/// The jobs a job needs: `needs` is one name or a list.
fn needs(job: &Yaml) -> Vec<String> {
    match &job["needs"] {
        Yaml::String(name) => vec![name.clone()],
        Yaml::Array(names) => names
            .iter()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect(),
        _ => vec![],
    }
}

fn is_attest(step: &Yaml) -> bool {
    action_key(step).is_some_and(|action| ATTEST_ACTIONS.contains(&action.as_str()))
}

/// Whether an attestation step covers an image in the registry.
fn attests_image(step: &Yaml) -> bool {
    !input(step, "subject-name").is_empty()
        && !input(step, "subject-digest").is_empty()
        && input(step, "push-to-registry").eq_ignore_ascii_case("true")
}

/// An input of a step as trimmed text; empty when missing.
fn input(step: &Yaml, key: &str) -> String {
    match &step["with"][key] {
        Yaml::String(text) => text.trim().to_owned(),
        Yaml::Boolean(flag) => flag.to_string(),
        Yaml::Integer(number) => number.to_string(),
        _ => String::new(),
    }
}

/// Whether a job pushes an image to a registry.
fn pushes_image(job: &Yaml) -> bool {
    steps(job).iter().any(|step| {
        step["run"].as_str().is_some_and(script_pushes)
            || (action_key(step).is_some_and(|action| PUSH_ACTIONS.contains(&action.as_str())) && action_pushes(step))
    })
}

/// A push action pushes unless `push` is missing or `false` (an expression
/// may be true), or when an output goes to a registry.
fn action_pushes(step: &Yaml) -> bool {
    let push = input(step, "push");
    (!push.is_empty() && !push.eq_ignore_ascii_case("false")) || registry_output(&input(step, "outputs"))
}

/// Whether a buildx output names a registry (`type=registry`, `push=true`).
fn registry_output(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    text.contains("type=registry") || text.contains("push=true")
}

/// The lines of a script without comments, continuation lines joined.
fn script_lines(script: &str) -> Vec<String> {
    script
        .replace("\\\n", " ")
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// Whether a line runs an image tool together with `push` (subcommand, flag
/// or registry output); a retag with `imagetools create` pushes no new image.
fn script_pushes(script: &str) -> bool {
    script_lines(script).iter().any(|line| {
        let words = shell_words(line);
        words.iter().any(|word| IMAGE_TOOLS.contains(&word.as_str()))
            && words.iter().any(|word| {
                word == "push"
                    || word == "--push"
                    || (word.starts_with("--push=") && !word.eq_ignore_ascii_case("--push=false"))
                    || registry_output(word)
            })
    })
}

/// The words of a shell line; quoted text is one word, without its quotes.
fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    let mut open = false;
    for c in line.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                open = true;
            }
            (None, c) if c.is_whitespace() => {
                if open {
                    words.push(std::mem::take(&mut word));
                    open = false;
                }
            }
            (None, c) => {
                word.push(c);
                open = true;
            }
        }
    }
    if open {
        words.push(word);
    }
    words
}

/// Whether a job adds files to a GitHub release.
fn adds_release_files(job: &Yaml) -> bool {
    steps(job).iter().any(|step| {
        step["run"]
            .as_str()
            .is_some_and(|script| script_lines(script).iter().any(|line| release_files(line) > 0))
            || action_key(step).is_some_and(|action| {
                RELEASE_ACTIONS
                    .iter()
                    .any(|(name, files)| action == *name && !input(step, files).is_empty())
            })
    })
}

/// The number of file arguments of a `gh release create` or `gh release
/// upload` in `line` (the first argument is the tag).
fn release_files(line: &str) -> usize {
    let words = shell_words(line);
    let Some(start) = words
        .windows(3)
        .position(|w| w[0] == "gh" && w[1] == "release" && (w[2] == "create" || w[2] == "upload"))
    else {
        return 0;
    };
    let mut positional: usize = 0;
    let mut rest = words.iter().skip(start + 3);
    while let Some(word) = rest.next() {
        if ["&&", "||", "|", ";"].contains(&word.as_str()) {
            break;
        }
        if VALUE_FLAGS.contains(&word.as_str()) {
            rest.next();
        } else if !word.starts_with('-') {
            positional += 1;
        }
    }
    positional.saturating_sub(1)
}

/// Findings of every `*.yml` and `*.yaml` file of `dir`, sorted by name.
#[must_use]
pub fn check_dir(dir: &Path) -> Vec<String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) => return vec![format!("{}: {error}", dir.display())],
    };
    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| {
            Path::new(name)
                .extension()
                .is_some_and(|ext| ext == "yml" || ext == "yaml")
        })
        .collect();
    names.sort();
    names
        .iter()
        .flat_map(|name| match fs::read_to_string(dir.join(name)) {
            Ok(text) => check(name, &text),
            Err(error) => vec![format!("{name}: {error}")],
        })
        .collect()
}

#[cfg(test)]
#[path = "workflow_images_tests.rs"]
mod tests;
