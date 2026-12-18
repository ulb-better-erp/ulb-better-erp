//! The CI step that checks the hardening of every Compose file (#597).

use std::fs;
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

/// Whether the step's `for overlay in compose.yaml compose.*.yaml` renders
/// the file.
fn rendered(name: &str) -> bool {
    name == "compose.yaml"
        || name
            .strip_prefix("compose.")
            .and_then(|rest| rest.rsplit_once('.'))
            .is_some_and(|(_, ext)| ext == "yaml")
}

/// The Compose files in the repository root that the step would not render.
fn escaping(names: &[&str]) -> Vec<String> {
    names
        .iter()
        .filter(|name| {
            let yaml = Path::new(name)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"));
            yaml && name.to_ascii_lowercase().contains("compose")
        })
        .filter(|name| !rendered(name))
        .map(|name| (*name).to_owned())
        .collect()
}

/// A privileged service, a host bind or the Docker socket in any Compose
/// file or profile reaches the preview host within minutes; the check must
/// see every service of every Compose file in every profile, so a new
/// overlay is covered without editing the workflow.
#[test]
fn every_compose_file_in_every_profile_is_checked_for_hardening() {
    let text = fs::read_to_string(root().join(".github/workflows/ci.yml")).expect("ci.yml");
    let docs = YamlLoader::load_from_str(&text).expect("ci.yml is YAML");
    let steps = docs[0]["jobs"]["image"]["steps"].as_vec().expect("job image has steps");
    let runs: Vec<&str> = steps
        .iter()
        .filter_map(|step| step["run"].as_str())
        .filter(|run| run.contains("cargo xtask compose-hardening"))
        .collect();
    assert_eq!(
        runs.len(),
        1,
        "job image needs one step running `cargo xtask compose-hardening`"
    );
    let run = runs[0];
    for needed in [
        "for overlay in compose.yaml compose.*.yaml",
        "--profile '*'",
        "config --no-env-resolution --format json",
        "--env-file demo.env",
        "--env-file production.env.example",
        "cargo xtask compose-hardening \"$PWD\"",
    ] {
        assert!(run.contains(needed), "the hardening step lacks `{needed}`:\n{run}");
    }
    let names: Vec<String> = fs::read_dir(root())
        .expect("repository root")
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_file())
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    assert!(names.contains(&"compose.yaml"), "compose.yaml in the repository root");
    assert_eq!(
        escaping(&names),
        Vec::<String>::new(),
        "Compose files that `compose.*.yaml` does not render; rename them"
    );
}

#[test]
fn compose_files_outside_the_glob_are_named() {
    assert_eq!(
        escaping(&[
            "compose.yaml",
            "compose.bi.yaml",
            "compose.yml",
            "docker-compose.yml",
            "compose.prod.yml",
            "compose..yaml",
            "Compose.yaml",
            "README.md",
        ]),
        vec!["compose.yml", "docker-compose.yml", "compose.prod.yml", "Compose.yaml"]
    );
}

/// The image job, and with it the hardening check, does not run for a
/// documentation-only change (`okf/`, `changes/`, `*.md`). A Compose file
/// that includes or extends another file would let such a change alter a
/// service unchecked; the render also hides where that file came from.
#[test]
fn compose_files_read_no_other_compose_file() {
    let mut found = Vec::new();
    for entry in fs::read_dir(root()).expect("repository root").filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !(name == "compose.yaml" || rendered(&name)) {
            continue;
        }
        let text = fs::read_to_string(entry.path()).expect("compose file");
        let docs = YamlLoader::load_from_str(&text).expect("Compose file is YAML");
        found.extend(reads_other_files(&name, &docs));
    }
    assert_eq!(
        found,
        Vec::<String>::new(),
        "Compose files that read other Compose files"
    );
}

/// `include` at the top level and `extends` with a `file` in a service.
fn reads_other_files(name: &str, docs: &[Yaml]) -> Vec<String> {
    let mut found = Vec::new();
    for doc in docs {
        if !doc["include"].is_badvalue() {
            found.push(format!("{name}: include"));
        }
        for (service, body) in doc["services"].as_hash().into_iter().flatten() {
            if !body["extends"]["file"].is_badvalue() {
                found.push(format!(
                    "{name}: service {} extends a file",
                    service.as_str().unwrap_or("?")
                ));
            }
        }
    }
    found
}

#[test]
fn includes_and_extended_files_are_named() {
    let text = "include: [okf/x.yaml]\nservices:\n  a:\n    extends: { file: okf/y.yaml, service: b }\n  b:\n    extends: c\n  c:\n    image: x\n";
    let docs = YamlLoader::load_from_str(text).expect("YAML");
    assert_eq!(
        reads_other_files("compose.yaml", &docs),
        vec!["compose.yaml: include", "compose.yaml: service a extends a file"]
    );
    let docs = YamlLoader::load_from_str("services: {a: {image: x}}").expect("YAML");
    assert_eq!(reads_other_files("compose.yaml", &docs), Vec::<String>::new());
}
