//! The image jobs of ci.yml: on 2026-12-22 both zone images were built one
//! after the other in one job, 40 to 51 minutes of the merge queue's 60, and
//! an image over its size budget failed only after both builds.

use std::fs;
use std::path::Path;

use yaml_rust2::{Yaml, YamlLoader};

fn builds(step: &Yaml) -> bool {
    step["uses"]
        .as_str()
        .is_some_and(|uses| uses.starts_with("docker/build-push-action@"))
}

/// Jobs that build two images one after the other, and image builds whose
/// next step is not the size check.
fn problems(jobs: &Yaml) -> Vec<String> {
    let mut problems = Vec::new();
    for (name, job) in jobs.as_hash().into_iter().flatten() {
        let name = name.as_str().unwrap_or("?");
        let steps = job["steps"].as_vec().map_or(&[][..], Vec::as_slice);
        if steps.iter().filter(|step| builds(step)).count() > 1 {
            problems.push(format!("{name}: builds two images one after the other; use the matrix"));
        }
        for (at, _) in steps.iter().enumerate().filter(|(_, step)| builds(step)) {
            let checked = steps
                .get(at + 1)
                .and_then(|step| step["run"].as_str())
                .is_some_and(|run| run.contains("cargo xtask image-check"));
            if !checked {
                problems.push(format!(
                    "{name}: the step after the image build is not `cargo xtask image-check`"
                ));
            }
        }
    }
    problems
}

#[test]
fn every_image_builds_in_its_own_job_and_is_checked_at_once() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let text = fs::read_to_string(path).expect("ci.yml");
    let workflow = &YamlLoader::load_from_str(&text).expect("YAML")[0];
    let jobs = &workflow["jobs"];
    assert_eq!(problems(jobs), Vec::<String>::new());
    let zones: Vec<_> = jobs["image-build"]["strategy"]["matrix"]["include"]
        .as_vec()
        .expect("image-build has a matrix")
        .iter()
        .map(|entry| (entry["zone"].as_str(), entry["features"].as_str()))
        .collect();
    assert_eq!(zones, [(Some("n"), Some("")), (Some("v3"), Some("zone-v3"))]);
}

/// The merge queue waits `check_response_timeout_minutes` for the CI Gate;
/// builds and smoke tests run one after the other, so their limits together
/// stay within it, and the gate waits for both.
#[test]
fn the_image_jobs_end_within_the_queues_patience() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join(".github/workflows/ci.yml")).expect("ci.yml");
    let workflow = &YamlLoader::load_from_str(&text).expect("YAML")[0];
    let jobs = &workflow["jobs"];
    let minutes = |job: &str| jobs[job]["timeout-minutes"].as_i64().expect("timeout-minutes");
    let ruleset = fs::read_to_string(root.join(".github/rulesets/main.json")).expect("main.json");
    // JSON is YAML.
    let ruleset = &YamlLoader::load_from_str(&ruleset).expect("JSON")[0];
    let patience = ruleset["rules"]
        .as_vec()
        .expect("rules")
        .iter()
        .find_map(|rule| rule["parameters"]["check_response_timeout_minutes"].as_i64())
        .expect("check_response_timeout_minutes");
    let limits = minutes("image-build") + minutes("image");
    assert!(limits <= patience, "{limits} minutes, the queue waits {patience}");
    let needs = |job: &str, other: &str| {
        jobs[job]["needs"]
            .as_vec()
            .is_some_and(|all| all.iter().any(|need| need.as_str() == Some(other)))
    };
    assert!(needs("image", "image-build"));
    assert!(needs("gate", "image-build") && needs("gate", "image"));
}

#[test]
fn a_late_check_and_a_second_build_are_found() {
    let jobs = &YamlLoader::load_from_str(
        "image:\n  steps:\n    - uses: docker/build-push-action@x\n    - uses: docker/build-push-action@x\n    - run: cargo xtask image-check a b\n",
    )
    .expect("YAML")[0];
    assert_eq!(
        problems(jobs),
        [
            "image: builds two images one after the other; use the matrix",
            "image: the step after the image build is not `cargo xtask image-check`",
        ]
    );
}
