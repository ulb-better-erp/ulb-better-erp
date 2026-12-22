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
