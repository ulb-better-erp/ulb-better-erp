//! The CI step that checks the hardening of every Compose file (#597).

use std::fs;
use std::path::Path;

use yaml_rust2::YamlLoader;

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
        "config --format json",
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
