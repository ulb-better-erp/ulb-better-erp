//! Checks of GitHub App tokens in the workflows (issue #593): a token made
//! by `actions/create-github-app-token` is scoped with `permission-*`
//! inputs and never reachable by build-time code (`build.rs`, proc-macros,
//! npm install scripts) that a dependency update can bring in.
//!
//! Per job with an app token:
//! 1. every app-token step sets at least one non-empty `permission-*` input;
//! 2. no step of the job, before or after the token, runs a build tool or a
//!    build action: code of a dependency that ran earlier can still leave
//!    hooks, `$GITHUB_ENV` entries or background processes that read the
//!    token or the private key later. Build in one job, hand the result over
//!    as an artifact, and make the token in a job of its own;
//! 3. no checkout gets the app token or persists credentials, and no
//!    checkout of the job persists credentials at all;
//! 4. the token reaches a `run` step only through `env:`, and no job output
//!    exposes it.

use std::fs;
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

/// The action that creates an app token.
const TOKEN_ACTION: &str = "actions/create-github-app-token";

/// Commands that build or install code and so run code of dependencies.
const BUILD_TOOLS: &[&str] = &[
    "bazel", "bun", "bunx", "bundle", "cargo", "cmake", "composer", "deno", "dotnet", "gmake", "gradle", "gradlew",
    "java", "just", "make", "mvn", "mvnw", "ninja", "node", "npm", "npx", "pip", "pip3", "pipx", "pnpm", "poetry",
    "rake", "rustc", "tox", "uv", "xtask", "yarn",
];

/// Commands that build only with one of the following sub-commands.
const BUILD_SUBCOMMANDS: &[(&str, &[&str])] = &[
    ("docker", &["build", "buildx", "--build"]),
    ("podman", &["build"]),
    ("go", &["build", "run", "test", "generate", "install", "vet"]),
    ("python", &["setup.py", "pip", "build"]),
    ("python3", &["setup.py", "pip", "build"]),
];

/// Actions that compile or run code of the repository and its dependencies.
const BUILD_ACTIONS: &[&str] = &[
    "actions-rs/cargo",
    "docker/bake-action",
    "docker/build-push-action",
    "github/codeql-action/autobuild",
    "gradle/actions",
    "gradle/gradle-build-action",
];

/// Findings of one workflow file `name` with the YAML `text`.
#[must_use]
pub fn check(name: &str, text: &str) -> Vec<String> {
    let docs = match YamlLoader::load_from_str(text) {
        Ok(docs) => docs,
        Err(error) => return vec![format!("{name}: not valid YAML: {error}")],
    };
    let Some(Yaml::Hash(jobs)) = docs.first().map(|doc| &doc["jobs"]) else {
        return vec![];
    };
    jobs.iter()
        .flat_map(|(job, body)| check_job(body).into_iter().map(move |problem| (job, problem)))
        .map(|(job, problem)| format!("{name}: job `{}`: {problem}", job.as_str().unwrap_or("?")))
        .collect()
}

/// Findings of one job, without the file and job name.
fn check_job(job: &Yaml) -> Vec<String> {
    let steps = job["steps"].as_vec().map_or(&[][..], Vec::as_slice);
    if !steps.iter().any(is_token_step) {
        return vec![];
    }
    let refs: Vec<String> = steps
        .iter()
        .filter(|step| is_token_step(step))
        .filter_map(|step| step["id"].as_str())
        .map(|id| format!("steps.{id}.outputs.token"))
        .collect();
    let mut problems = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let label = label(step, index);
        if is_token_step(step) && !has_permissions(step) {
            problems.push(format!("{label}: {TOKEN_ACTION} sets no `permission-*` input"));
        }
        if action_key(step).as_deref() == Some("actions/checkout") {
            problems.extend(check_checkout(step, &refs).into_iter().map(|p| format!("{label}: {p}")));
        }
        problems.extend(check_build(step, &refs).into_iter().map(|p| format!("{label}: {p}")));
    }
    if let Yaml::Hash(outputs) = &job["outputs"] {
        for (key, value) in outputs {
            if value.as_str().is_some_and(|text| mentions(text, &refs)) {
                let key = key.as_str().unwrap_or("?");
                problems.push(format!("output `{key}` exposes the app token to other jobs"));
            }
        }
    }
    problems
}

/// Findings of an `actions/checkout` step in a job with an app token.
fn check_checkout(step: &Yaml, refs: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    if step["with"]["token"]
        .as_str()
        .is_some_and(|token| mentions(token, refs))
    {
        problems.push("actions/checkout gets the app token".to_owned());
    }
    if persists(&step["with"]["persist-credentials"]) {
        problems.push(
            "actions/checkout persists credentials in a job with an app token; set `persist-credentials: false`"
                .to_owned(),
        );
    }
    problems
}

/// Findings of a step of a job that makes an app token.
fn check_build(step: &Yaml, refs: &[String]) -> Vec<String> {
    let mut problems = Vec::new();
    if let Some(script) = step["run"].as_str() {
        if let Some(tool) = build_tool(script) {
            problems.push(format!(
                "runs `{tool}` in a job that makes an app token; build in another job"
            ));
        }
        if mentions(script, refs) {
            problems.push("puts the app token into the script; pass it through `env:`".to_owned());
        }
    }
    if let Some(action) = uses(step).filter(|action| is_build_action(&action.to_ascii_lowercase())) {
        problems.push(format!(
            "uses the build action `{action}` in a job that makes an app token; build in another job"
        ));
    }
    problems
}

/// Whether a `persist-credentials` value leaves the credentials in
/// `.git/config`; the default of `actions/checkout` is `true`.
fn persists(value: &Yaml) -> bool {
    match value {
        Yaml::Boolean(flag) => *flag,
        Yaml::String(text) => !text.trim().eq_ignore_ascii_case("false"),
        _ => true,
    }
}

/// The action of a step without its `@ref`, if any.
pub(crate) fn uses(step: &Yaml) -> Option<&str> {
    let action = step["uses"].as_str()?;
    Some(action.split('@').next().unwrap_or(action).trim())
}

/// `uses:` of a step in lower case: GitHub ignores the case of owner and repository.
pub(crate) fn action_key(step: &Yaml) -> Option<String> {
    uses(step).map(str::to_ascii_lowercase)
}

fn is_token_step(step: &Yaml) -> bool {
    action_key(step).as_deref() == Some(TOKEN_ACTION)
}

fn has_permissions(step: &Yaml) -> bool {
    step["with"].as_hash().is_some_and(|with| {
        with.iter().any(|(key, value)| {
            key.as_str().is_some_and(|key| key.starts_with("permission-"))
                && match value {
                    Yaml::String(text) => !text.trim().is_empty() && !text.contains("${{"),
                    Yaml::Null | Yaml::BadValue => false,
                    _ => true,
                }
        })
    })
}

/// Local actions (`./`) and container actions run code of the repository or
/// an image; the listed actions compile.
pub(crate) fn is_build_action(action: &str) -> bool {
    action.starts_with("./") || action.starts_with("docker://") || BUILD_ACTIONS.contains(&action)
}

/// Whether `text` names one of the token outputs `refs`.
fn mentions(text: &str, refs: &[String]) -> bool {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let compact = compact
        .replace("['", ".")
        .replace("[\"", ".")
        .replace("']", "")
        .replace("\"]", "");
    refs.iter().any(|reference| compact.contains(reference.as_str()))
}

/// The first build tool a shell script runs, ignoring comment lines.
pub(crate) fn build_tool(script: &str) -> Option<String> {
    let words: Vec<&str> = script
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .flat_map(|line| line.split(|c: char| c.is_whitespace() || ";|&()`$\"'{}<>=".contains(c)))
        .filter(|word| !word.is_empty())
        .map(|word| word.rsplit('/').next().unwrap_or(word))
        .collect();
    words.iter().enumerate().find_map(|(index, word)| {
        if BUILD_TOOLS.contains(word) || word.to_ascii_lowercase().ends_with(".sh") {
            return Some((*word).to_owned());
        }
        let (_, subs) = BUILD_SUBCOMMANDS.iter().find(|(command, _)| command == word)?;
        let next = words.iter().skip(index + 1).take(3).find(|next| subs.contains(next))?;
        Some(format!("{word} {next}"))
    })
}

/// A step's name for findings: `name`, `id`, `uses` or its position.
pub(crate) fn label(step: &Yaml, index: usize) -> String {
    let name = ["name", "id", "uses"].iter().find_map(|key| step[*key].as_str());
    name.map_or_else(|| format!("step {}", index + 1), |name| format!("step `{name}`"))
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
#[path = "workflow_tokens_tests.rs"]
mod tests;
