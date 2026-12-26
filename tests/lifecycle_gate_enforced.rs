//! The registry runs the lifecycle gate before every write a practice
//! names (SLC-01.12, SLC-01.16), so no practice can store a record past
//! it. This test program alone registers a practice `reviews` with one
//! write command that would store anything; the gate must refuse it on a
//! service nobody may read, in a phase that does not offer reviews, and
//! out of service, on both doors. A second practice `problems` of the
//! bundle `work-items` proves that each write asks the switch of its own
//! practice's bundle.

mod doors;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::lifecycle::{self, Count, CountFuture, LifecyclePractice, Records};
use app::registry::{Call, Command, CommandSpace, Method, SpaceFuture, SpaceOf};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_service_catalog::lifecycle::Practice;

const WRITE: &str = "service_catalog.planted_review";
const PROBLEM: &str = "work_items.planted_problem";

fn nothing(_: u64, _: Vec<u64>) -> CountFuture {
    Box::pin(async { Ok(std::collections::BTreeMap::<u64, Count>::new()) })
}

inventory::submit! {
    Command {
        bundle: "service-catalog", name: WRITE, method: Method::Post, path: "/api/services/{service}/planted-review",
        status: 201,
        description: "A planted write of the practice reviews; stores nothing.",
        input_schema: || json!({
            "type": "object",
            "properties": { "service": { "type": "integer", "minimum": 1 } },
            "required": ["service"],
            "additionalProperties": false,
        }),
        run: |_| Box::pin(async { Ok(json!({ "stored": true })) }),
    }
}
/// The service is no space; the gate answers who may read it.
fn no_space(_: &Call) -> SpaceFuture<'_> {
    Box::pin(async { Ok(None) })
}
inventory::submit! { CommandSpace { command: WRITE, space: SpaceOf::Object(no_space) } }

inventory::submit! {
    Command {
        bundle: "work-items", name: PROBLEM, method: Method::Post, path: "/api/services/{service}/planted-problem",
        status: 201,
        description: "A planted write of the practice problems; stores nothing.",
        input_schema: || json!({
            "type": "object",
            "properties": { "service": { "type": "integer", "minimum": 1 } },
            "required": ["service"],
            "additionalProperties": false,
        }),
        run: |_| Box::pin(async { Ok(json!({ "stored": true })) }),
    }
}
inventory::submit! { CommandSpace { command: PROBLEM, space: SpaceOf::Object(no_space) } }

inventory::submit! {
    LifecyclePractice {
        bundle: "work-items",
        key: "problems",
        records: Some(Records { table: "services", service_column: "id", prefix: None, writes: &[PROBLEM] }),
        count: nothing,
    }
}

inventory::submit! {
    LifecyclePractice {
        bundle: "service-catalog",
        key: "reviews",
        records: Some(Records { table: "services", service_column: "id", prefix: None, writes: &[WRITE] }),
        count: nothing,
    }
}

async fn unit(parent: Option<&OrgUnit>, key: &str, isolated: bool, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: !isolated
    })
    .await
    .unwrap();
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
    .unwrap()
}

async fn join(unit: &OrgUnit) -> User {
    let user = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await
    .unwrap();
    user
}

async fn stand(id: u64, phase: &str, retirement: Option<&str>) {
    let id = id.cast_signed();
    laravel::db::query!("UPDATE services SET phase = {phase}, retirement = {retirement} WHERE id = {id}")
        .statement()
        .await
        .unwrap();
}

async fn write(app: &Application, user: &User, id: u64) -> [(u16, Value); 2] {
    write_as(app, user, WRITE, id).await
}

async fn write_as(app: &Application, user: &User, name: &str, id: u64) -> [(u16, Value); 2] {
    let command = app::registry::command(name).unwrap();
    let input = json!({ "service": id });
    [
        doors::rest(app, user, command, &input).await,
        doors::tool(app, user, command, &input).await,
    ]
}

fn statuses(answers: &[(u16, Value)]) -> Vec<u16> {
    answers.iter().map(|(status, _)| *status).collect()
}

#[laravel::test]
async fn the_registry_refuses_every_write_past_the_gate(app: Application) {
    let root = unit(None, "directorate", false, "ULB").await;
    let lending = unit(Some(&root), "team", false, "Ausleihe").await;
    let outsider = join(&unit(Some(&root), "institute", true, "Institut").await).await;
    let lead = join(&lending).await;
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .unwrap();
    let input = json!({
        "owner_unit_id": lending.id,
        "values": { "name": "Fernleihe digital", "shortDescription": "Ein Dienst.", "visibilityLevel": "privat" },
    });
    let store = app::registry::command("service_catalog.store").unwrap();
    let (status, body) = doors::rest(&app, &lead, store, &input).await;
    assert_eq!(status, 201, "{body}");
    let id = body["id"].as_u64().unwrap();

    assert_eq!(statuses(&write(&app, &outsider, id).await), [404, 404], "unreadable");
    assert_eq!(statuses(&write(&app, &lead, id + 1000).await), [404, 404], "missing");
    let refused = write(&app, &lead, id).await;
    assert_eq!(statuses(&refused), [422, 422], "phase 1 offers no reviews: {refused:?}");
    assert!(refused[0].1.to_string().contains("Reviews gibt es erst"), "{refused:?}");
    stand(id, "operate", Some("retired")).await;
    let refused = write(&app, &lead, id).await;
    assert_eq!(statuses(&refused), [422, 422], "{refused:?}");
    assert!(refused[0].1.to_string().contains("außer Betrieb"), "{refused:?}");
    stand(id, "operate", None).await;
    assert_eq!(statuses(&write(&app, &lead, id).await), [201, 201], "in operation");
    assert_eq!(
        statuses(&write_as(&app, &lead, PROBLEM, id).await),
        [201, 201],
        "problems in operation"
    );

    // The gate asks the switch of the practice's own bundle: with work
    // items off, problems are gone (the registry refuses their writes even
    // before, 403) and reviews stay open.
    app::registry::set_switch("work-items", 0, false).await.unwrap();
    let gone = lifecycle::admit(lead.id, id, Practice::Problems).await.map(|_| ());
    assert_eq!(
        gone.map_err(|error| error.status().as_u16()),
        Err(404),
        "work items off"
    );
    assert!(
        lifecycle::admit(lead.id, id, Practice::Reviews).await.is_ok(),
        "reviews stay on"
    );
    assert_eq!(statuses(&write(&app, &lead, id).await), [201, 201], "reviews stay on");
}
