//! Connections cleared per class (#369, DAC-01, `okf/architecture/data-access.md`):
//! an outbox entry for a connection not cleared for its data is held; raising
//! a clearance needs a second person; REST and MCP answer alike. The fixture
//! handlers `dactest.*` exist only in this test binary. The pure rules are
//! tested in `crates/core/src/data_access_tests.rs`.

mod doors;

use std::sync::atomic::{AtomicU32, Ordering};

use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::connections::{self, DataConnection};
use app::outbox::{self, Connection, Delivery, HandlerFuture, OutboxEntry, OutboxHandler};
use app::registry::Command;
use app::roles::{Role, RoleAssignment, RolePermission};
use laravel::db;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ulb_core::InformationClass;
use ulb_core::outbox::Outcome;
use ulb_core::zone::data_access::CONNECTIONS_CLEAR;

static SENT: AtomicU32 = AtomicU32::new(0);

fn send(_: Delivery) -> HandlerFuture {
    SENT.fetch_add(1, Ordering::SeqCst);
    Box::pin(async { Outcome::Delivered })
}

inventory::submit! {
    OutboxHandler {
        kind: "dactest.send",
        run: send,
        connection: Connection::External { kind: "dactest", carries: InformationClass::V2 },
    }
}

/// The root unit and two holders of the clearing key there.
struct Org {
    first: User,
    second: User,
    stranger: User,
}

async fn org() -> Org {
    let kind = create!(OrgUnitKind {
        key: "ebene",
        label: "Ebene",
        isolated: false,
        owns_services: false
    })
    .await
    .unwrap();
    let root = create!(OrgUnit {
        parent_id: None,
        kind_id: kind.id,
        name: "Wurzel"
    })
    .await
    .unwrap();
    let role = create!(Role {
        org_unit_id: root.id,
        name: "Anbindungen"
    })
    .await
    .unwrap();
    create!(RolePermission {
        role_id: role.id,
        permission: CONNECTIONS_CLEAR
    })
    .await
    .unwrap();
    let mut holders = Vec::new();
    for _ in 0..2 {
        let user = User::factory().create().await.unwrap();
        create!(OrgUnitMember {
            org_unit_id: root.id,
            user_id: user.id
        })
        .await
        .unwrap();
        create!(RoleAssignment {
            role_id: role.id,
            user_id: user.id,
            org_unit_id: root.id
        })
        .await
        .unwrap();
        holders.push(user);
    }
    let stranger = User::factory().create().await.unwrap();
    create!(OrgUnitMember {
        org_unit_id: root.id,
        user_id: stranger.id
    })
    .await
    .unwrap();
    let second = holders.pop().unwrap();
    let first = holders.pop().unwrap();
    Org {
        first,
        second,
        stranger,
    }
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("no command {name}"))
}

/// Calls `name` through both doors with the same input and requires the
/// same status; returns the REST answer.
async fn both(app: &Application, user: &User, name: &str, input: Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), &input).await;
    let tool = doors::tool(app, user, command(name), &input).await;
    assert_eq!(rest.0, tool.0, "{name}: REST {rest:?}, MCP {tool:?}");
    rest
}

async fn entry(key: &str) -> OutboxEntry {
    db::query!("SELECT * FROM outbox_entries WHERE dedupe_key = {key}")
        .select_one_as::<OutboxEntry>()
        .await
        .unwrap()
        .unwrap()
}

#[laravel::test]
async fn every_handler_declares_its_connection_and_the_known_kinds_are_listed(_app: Application) {
    assert_eq!(outbox::check(), Vec::<String>::new());
    let kinds = connections::kinds();
    for kind in ["dactest", "gitlab", "mail"] {
        assert!(kinds.contains(&kind), "{kinds:?}");
    }
}

#[laravel::test]
async fn a_new_connection_kind_is_closed_until_cleared(_app: Application) {
    assert_eq!(connections::cleared("dactest").await.unwrap(), InformationClass::V1);
    assert_eq!(connections::cleared("gitlab").await.unwrap(), InformationClass::V2);
    assert_eq!(connections::cleared("mail").await.unwrap(), InformationClass::V2);
    assert!(
        connections::held(Connection::Internal).await.is_none(),
        "internal hand-overs never wait"
    );
    let held = connections::held(Connection::External {
        kind: "dactest",
        carries: InformationClass::V2,
    })
    .await
    .unwrap();
    assert!(held.contains("cleared up to V1, the data is V2"), "{held}");
}

#[laravel::test]
async fn an_entry_above_the_clearance_is_held_and_sent_once_cleared(app: Application) {
    let org = org().await;
    outbox::record("dactest.send", "dac-1", &json!({})).await.unwrap();
    let before = SENT.load(Ordering::SeqCst);
    outbox::deliver_due(10).await.unwrap();
    assert_eq!(
        SENT.load(Ordering::SeqCst),
        before,
        "nothing leaves above the clearance"
    );
    let held = entry("dac-1").await;
    assert_eq!(held.status, "pending");
    assert!(held.last_error.unwrap_or_default().starts_with("held:"));

    for user in [&org.first, &org.second] {
        both(
            &app,
            user,
            "data_access.connections.clear",
            json!({ "kind": "dactest", "class": "V2" }),
        )
        .await;
    }
    assert_eq!(connections::cleared("dactest").await.unwrap(), InformationClass::V2);
    db::query!("UPDATE outbox_entries SET available_at = now() WHERE dedupe_key = 'dac-1'")
        .update()
        .await
        .unwrap();
    outbox::deliver_due(10).await.unwrap();
    assert_eq!(entry("dac-1").await.status, "done");
    assert!(SENT.load(Ordering::SeqCst) > before);
}

#[laravel::test]
async fn clearing_a_connection_needs_a_second_person(app: Application) {
    let org = org().await;
    let input = json!({ "kind": "dactest", "class": "V2" });
    let (status, body) = doors::rest(&app, &org.first, command("data_access.connections.clear"), &input).await;
    assert_eq!((status, body["status"].as_str()), (200, Some("requested")), "{body}");
    // The same person again: still only a request.
    let (_, body) = doors::tool(&app, &org.first, command("data_access.connections.clear"), &input).await;
    assert_eq!(body["status"], "requested", "{body}");
    assert_eq!(connections::cleared("dactest").await.unwrap(), InformationClass::V1);

    let (_, list) = doors::rest(&app, &org.second, command("data_access.connections.index"), &json!({})).await;
    let dactest = list["connections"]
        .as_array()
        .unwrap()
        .iter()
        .find(|connection| connection["kind"] == "dactest")
        .cloned()
        .unwrap();
    assert_eq!(dactest["requested_up_to"], "V2");
    assert_eq!(dactest["requested_by_you"], false);
    assert!(
        dactest.as_object().unwrap().keys().all(|key| key != "requested_by"),
        "who asked is never named: {dactest}"
    );

    // A second person for another class does not apply the first request.
    let (_, body) = doors::rest(
        &app,
        &org.second,
        command("data_access.connections.clear"),
        &json!({ "kind": "dactest", "class": "V1" }),
    )
    .await;
    assert_eq!(body["status"], "cleared", "lowering or keeping applies at once: {body}");
    assert_eq!(connections::cleared("dactest").await.unwrap(), InformationClass::V1);

    let (_, body) = doors::rest(&app, &org.first, command("data_access.connections.clear"), &input).await;
    assert_eq!(body["status"], "requested");
    let (_, body) = doors::tool(&app, &org.second, command("data_access.connections.clear"), &input).await;
    assert_eq!(body["status"], "cleared", "{body}");
    assert_eq!(connections::cleared("dactest").await.unwrap(), InformationClass::V2);

    // Lowering applies at once, by one person.
    let (_, body) = doors::rest(
        &app,
        &org.first,
        command("data_access.connections.clear"),
        &json!({ "kind": "dactest", "class": "V1" }),
    )
    .await;
    assert_eq!(body["status"], "cleared");
    assert_eq!(connections::cleared("dactest").await.unwrap(), InformationClass::V1);
}

#[laravel::test]
async fn only_key_holders_at_the_root_see_and_clear_connections(app: Application) {
    let org = org().await;
    let (status, _) = both(&app, &org.stranger, "data_access.connections.index", json!({})).await;
    assert_eq!(status, 403);
    let (status, _) = both(
        &app,
        &org.stranger,
        "data_access.connections.clear",
        json!({ "kind": "gitlab", "class": "V1" }),
    )
    .await;
    assert_eq!(status, 403);
    assert_eq!(connections::cleared("gitlab").await.unwrap(), InformationClass::V2);
    let (status, _) = both(
        &app,
        &org.first,
        "data_access.connections.clear",
        json!({ "kind": "nirgends", "class": "V1" }),
    )
    .await;
    assert_eq!(status, 404);
    let (status, _) = both(
        &app,
        &org.first,
        "data_access.connections.clear",
        json!({ "kind": "gitlab", "class": "V4" }),
    )
    .await;
    assert_eq!(status, 422);
    if !cfg!(feature = "zone-v3") {
        let (status, _) = both(
            &app,
            &org.first,
            "data_access.connections.clear",
            json!({ "kind": "gitlab", "class": "V3" }),
        )
        .await;
        assert_eq!(status, 422, "zone N admits no V3");
    }
    let stored: Vec<DataConnection> = db::query!("SELECT * FROM data_connections ORDER BY kind")
        .select_as::<DataConnection>()
        .await
        .unwrap();
    assert!(stored.iter().all(|row| row.requested_by.is_none()));
}
