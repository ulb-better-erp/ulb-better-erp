//! The start check of the lifecycle practices (SLC-01.11, SLC-01.23) finds
//! what it promises: this test program alone registers a practice whose
//! records name no mandatory service column and whose write command does
//! not require the service, and one whose own artefacts have no class. The
//! other test programs start the application, so the real registrations
//! have no problem; here the check must name every planted one.

use app::registry::lifecycle::{Count, CountFuture, LifecyclePractice, Records};

fn nothing(_: u64, _: Vec<u64>) -> CountFuture {
    Box::pin(async { Ok(std::collections::BTreeMap::<u64, Count>::new()) })
}

inventory::submit! {
    LifecyclePractice {
        bundle: "service-catalog",
        key: "changes",
        records: Some(Records {
            table: "planted_changes",
            service_column: "",
            prefix: None,
            writes: &["service_catalog.feedback.mine"],
        }),
        count: nothing,
    }
}

inventory::submit! {
    LifecyclePractice {
        bundle: "service-catalog",
        key: "contracts",
        records: Some(Records {
            table: "planted_contracts",
            service_column: "service_id",
            prefix: Some("ZZ"),
            writes: &["service_catalog.practices"],
        }),
        count: nothing,
    }
}

fn start_problems() -> String {
    app::registry::check().expect_err("a wrong practice stops the start")
}

#[test]
fn a_practice_without_mandatory_service_reference_stops_the_start_req_slc_01_11_0809() {
    let found = start_problems();
    assert!(
        found.contains(
            "bundle `service-catalog`: lifecycle practice `changes` must name the table of its records and their \
             mandatory service column"
        ),
        "{found}"
    );
    assert!(
        found.contains(
            "bundle `service-catalog`: lifecycle practice `changes`: command `service_catalog.feedback.mine` does \
             not require the integer `service`"
        ),
        "{found}"
    );
}

#[test]
fn a_practice_with_unclassed_artefacts_stops_the_start_req_slc_01_23_2ae2() {
    let found = start_problems();
    assert!(
        found.contains(
            "bundle `service-catalog`: lifecycle practice `contracts`: its artefacts `ZZ` have no class (CLS-02)"
        ),
        "{found}"
    );
    // Its write is a GET of the catalog, which writes nothing.
    assert!(
        found.contains(
            "bundle `service-catalog`: lifecycle practice `contracts`: command `service_catalog.practices` is a GET \
             and writes nothing"
        ),
        "{found}"
    );
    assert_eq!(found.matches("practice `contracts`").count(), 2, "{found}");
}

#[test]
fn only_the_planted_practices_have_problems() {
    let problems = app::registry::lifecycle::problems();
    assert_eq!(problems.len(), 5, "{problems:?}");
    assert!(
        problems
            .iter()
            .all(|line| line.contains("`changes`") || line.contains("`contracts`"))
    );
}
