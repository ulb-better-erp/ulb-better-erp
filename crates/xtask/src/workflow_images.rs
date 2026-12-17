//! Checks of container images and release files in the workflows (issue #594).
//!
//! 1. A job that pushes an image (`docker push`, `docker buildx build
//!    --push`, `docker/build-push-action` with `push: true`) is covered by an
//!    attestation step (`actions/attest`) in the job itself or in a job that
//!    needs it, with a subject name, a subject digest and `push-to-registry`.
//!    A retag (`imagetools create`) pushes no new image.
//! 2. A job with an attestation step has `id-token: write` and
//!    `attestations: write`.
//! 3. A job with `id-token: write` runs no build tool and no build action: the
//!    OIDC token signs the attestation and stays out of reach of build code
//!    (as the app token of `workflow_tokens`, issue #593).
//! 4. A job that creates a GitHub release with files needs a job that attests
//!    files (`subject-path`) first.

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

/// Options of `gh release create` that take a value.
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
        }
        if creates_release_with_files(job) && !self.files_attested_before(name) {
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
            || (action_key(step).as_deref() == Some("docker/build-push-action")
                && input(step, "push").eq_ignore_ascii_case("true"))
    })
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

fn script_pushes(script: &str) -> bool {
    script_lines(script).iter().any(|line| {
        let words: Vec<&str> = line.split_whitespace().collect();
        words.windows(2).any(|pair| pair == ["docker", "push"])
            || (words.contains(&"docker")
                && words.iter().any(|word| *word == "build" || *word == "buildx")
                && words.contains(&"--push"))
    })
}

/// Whether a job runs `gh release create` with files after the tag.
fn creates_release_with_files(job: &Yaml) -> bool {
    steps(job)
        .iter()
        .filter_map(|step| step["run"].as_str())
        .flat_map(script_lines)
        .any(|line| release_files(&line) > 0)
}

/// The number of file arguments of a `gh release create` in `line`.
fn release_files(line: &str) -> usize {
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some(start) = words.windows(3).position(|w| w == ["gh", "release", "create"]) else {
        return 0;
    };
    let mut positional: usize = 0;
    let mut rest = words.iter().skip(start + 3);
    while let Some(word) = rest.next() {
        if ["&&", "||", "|", ";"].contains(word) {
            break;
        }
        if VALUE_FLAGS.contains(word) {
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
