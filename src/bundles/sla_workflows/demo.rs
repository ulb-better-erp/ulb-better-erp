//! Demo set `sla-workflows`: the central catalog with three categories,
//! created through the same functions as the commands by the admin. "VPN-
//! Zugang" runs on a flow with a test step, "VPN-Zugang für Gast" on a short
//! flow without it (TKT-07), "Allgemeine Anfrage" on the workflow bound to
//! tickets; their SLAs count in service hours or around the clock.

use serde_json::{Value, json};

use super::{KEY, SlaCategory, store};
use crate::bundles::workflows::{Workflow, create as create_workflow};
use crate::identity::demo::{ADMIN, account};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-roles"],
        description: "Categories VPN-Zugang (flow with test step), VPN-Zugang für Gast (short flow) and Allgemeine \
            Anfrage, with SLAs in service hours or around the clock",
        seed: seed_categories,
    }
}

/// Service hours of the department, with the holidays at the turn of the year.
fn office(minutes: u32) -> Value {
    json!({
        "resolve_minutes": minutes,
        "clock": { "kind": "service_hours", "days": [1, 2, 3, 4, 5], "from": 480, "to": 960,
            "holidays": ["2026-12-24", "2026-12-25", "2026-12-26", "2026-12-31", "2027-01-01"] }
    })
}

/// A VPN request: set up, test, done.
fn with_test() -> Value {
    json!({
        "states": [
            { "key": "neu", "label": "Neu", "category": "todo" },
            { "key": "einrichtung", "label": "Einrichtung", "category": "in_progress" },
            { "key": "test", "label": "Test", "category": "in_progress" },
            { "key": "erledigt", "label": "Erledigt", "category": "done" }
        ],
        "initial": "neu",
        "transitions": [
            { "key": "einrichten", "label": "Einrichten", "from": ["neu"], "to": "einrichtung" },
            { "key": "testen", "label": "Testen", "from": ["einrichtung"], "to": "test" },
            { "key": "abschliessen", "label": "Abschließen", "from": ["test"], "to": "erledigt" }
        ]
    })
}

/// A guest's VPN access: set up, done; no test step (TKT-07).
fn without_test() -> Value {
    json!({
        "states": [
            { "key": "neu", "label": "Neu", "category": "todo" },
            { "key": "einrichtung", "label": "Einrichtung", "category": "in_progress" },
            { "key": "erledigt", "label": "Erledigt", "category": "done" }
        ],
        "initial": "neu",
        "transitions": [
            { "key": "einrichten", "label": "Einrichten", "from": ["neu"], "to": "einrichtung" },
            { "key": "abschliessen", "label": "Abschließen", "from": ["einrichtung"], "to": "erledigt" }
        ]
    })
}

async fn workflow(admin: u64, key: &str, name: &str, definition: &Value) -> laravel::Result<u64> {
    Ok(match Workflow::first_where(Workflow::key.eq(key)).await? {
        Some(workflow) => workflow.id,
        None => create_workflow(admin, key, name, definition).await?.id,
    })
}

fn seed_categories(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let admin = account(ADMIN).await?.id;
        let tested = workflow(admin, "vpn", "VPN-Zugang mit Test", &with_test()).await?;
        let guest = workflow(admin, "vpn_gast", "VPN-Zugang ohne Test", &without_test()).await?;
        for (name, workflow, sla) in [
            ("VPN-Zugang", Some(tested), office(16 * 60)),
            ("VPN-Zugang für Gast", Some(guest), office(4 * 60)),
            (
                "Allgemeine Anfrage",
                None,
                json!({ "resolve_minutes": 3 * 24 * 60, "clock": { "kind": "always" } }),
            ),
        ] {
            if SlaCategory::first_where(SlaCategory::name.eq(name)).await?.is_none() {
                store(admin, &json!({ "name": name, "workflow_id": workflow, "sla": sla })).await?;
            }
        }
        Ok(())
    })
}
