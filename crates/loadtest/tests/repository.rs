//! The scenario files of this repository (okf/ops/load-test.md): they form
//! a valid plan, and every bundle crate brings its own `load.json`, so a
//! new bundle cannot slip past the load test unnoticed.

use std::path::{Path, PathBuf};

use ulb_load::scenario::{Plan, bundle_crates, load};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_scenario_files_form_a_valid_plan() {
    let plan = Plan::new(load(&root()).unwrap()).unwrap_or_else(|problems| panic!("{problems}"));
    assert!(plan.areas.iter().any(|(area, _)| area == "core"));
    assert!(
        plan.steps.iter().any(ulb_load::scenario::Step::writes),
        "the load test writes, too"
    );
    assert!(plan.steps.iter().any(|step| !step.writes()), "and reads");
}

#[test]
fn every_bundle_crate_has_a_load_scenario_req_tkt_04_1_136a() {
    let missing: Vec<String> = bundle_crates(&root())
        .unwrap()
        .into_iter()
        .filter(|dir| !dir.join("load.json").is_file())
        .map(|dir| dir.display().to_string())
        .collect();
    assert!(
        missing.is_empty(),
        "add load.json (steps, or a `reason` why there are none) to: {missing:?}"
    );
}
