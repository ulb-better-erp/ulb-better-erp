//! The overview asks each built practice once for the services the reader
//! reads and shows only those counts (SLC-01.4): this test program alone
//! registers a practice `changes` of the bundle `work-items` that records
//! what it was asked and answers also for a service nobody asked about.
//! Switched off, the practice counts nothing, never 0.

mod doors;

use std::collections::BTreeMap;
use std::sync::Mutex;

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::lifecycle::{Count, CountFuture, LifecyclePractice};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// What the practice was asked: viewer and services.
static ASKED: Mutex<Vec<(u64, Vec<u64>)>> = Mutex::new(Vec::new());

/// A service number nobody reads.
const FOREIGN: u64 = 9_999_999;

fn changes(viewer: u64, services: Vec<u64>) -> CountFuture {
    ASKED.lock().unwrap().push((viewer, services.clone()));
    Box::pin(async move {
        let mut out: BTreeMap<u64, Count> = services
            .iter()
            .enumerate()
            .map(|(n, id)| {
                (
                    *id,
                    Count {
                        open: n as u64 + 1,
                        next_date: None,
                    },
                )
            })
            .collect();
        out.insert(
            FOREIGN,
            Count {
                open: 42,
                next_date: None,
            },
        );
        Ok(out)
    })
}

inventory::submit! {
    LifecyclePractice { bundle: "work-items", key: "changes", records: None, count: changes }
}

async fn unit(parent: Option<&OrgUnit>, key: &str, name: &str) -> OrgUnit {
    let kind = create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: false,
        owns_services: true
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

async fn overview(app: &Application, user: &User) -> Vec<Value> {
    let command = app::registry::command("service_catalog.lifecycle").unwrap();
    let (status, body) = doors::rest(app, user, command, &json!({})).await;
    assert_eq!(status, 200, "{body}");
    body.as_array().unwrap().clone()
}

#[laravel::test]
async fn the_overview_shows_the_counts_of_readable_services_only(app: Application) {
    let root = unit(None, "directorate", "ULB").await;
    let lending = unit(Some(&root), "team", "Ausleihe").await;
    let lead = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: lending.id,
        user_id: lead.id
    })
    .await
    .unwrap();
    app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, lead.id, lending.id)
        .await
        .unwrap();
    let store = app::registry::command("service_catalog.store").unwrap();
    let mut ids = Vec::new();
    for name in ["Fernleihe", "Mikrofilm"] {
        let input = json!({
            "owner_unit_id": lending.id,
            "values": { "name": name, "shortDescription": "Ein Dienst.", "visibilityLevel": "öffentlich" },
        });
        let (status, body) = doors::rest(&app, &lead, store, &input).await;
        assert_eq!(status, 201, "{body}");
        ids.push(body["id"].as_u64().unwrap());
    }

    ASKED.lock().unwrap().clear();
    let rows = overview(&app, &lead).await;
    assert_eq!(
        *ASKED.lock().unwrap(),
        [(lead.id, ids.clone())],
        "asked once, for the readable services"
    );
    let counts: Vec<Value> = rows
        .iter()
        .map(|row| row["counts"]["changes"]["open"].clone())
        .collect();
    assert_eq!(counts, [json!(1), json!(2)]);
    assert!(rows.iter().all(|row| row["id"] != json!(FOREIGN)));
    assert_eq!(rows[0]["counts"]["problems"], Value::Null);

    // The service page asks for its one service and gets the same count.
    let practices = app::registry::command("service_catalog.practices").unwrap();
    let (_, body) = doors::rest(&app, &lead, practices, &json!({ "service": ids[1] })).await;
    assert_eq!(body["practices"][0]["count"]["open"], 1);

    app::registry::set_switch("work-items", 0, false).await.unwrap();
    let rows = overview(&app, &lead).await;
    assert!(
        rows.iter().all(|row| row["counts"]["changes"] == Value::Null),
        "switched off: {rows:?}"
    );
    let (_, body) = doors::rest(&app, &lead, practices, &json!({ "service": ids[1] })).await;
    assert_eq!(body["practices"][0]["count"], Value::Null);
}
