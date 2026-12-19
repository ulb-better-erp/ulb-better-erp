//! Checklists on tickets (#391, WI-07.2): the service team keeps a
//! checklist on a ticket through the checklists of the bundle
//! `work-items`, on REST and MCP alike; the requester never sees it.

mod doors;
mod ticket_fixture;

use app::models::User;
use app::registry::{Command, set_switch};
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ticket_fixture::{fixture, open_desk, ticket_id};

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

/// Calls `name` on both doors; asserts the same status, and the same
/// answer for a read.
async fn both(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 < 300 && command(name).method == app::registry::Method::Get {
        assert_eq!(rest.1, mcp.1, "{name}");
    }
    rest
}

#[laravel::test]
async fn the_team_keeps_a_checklist_on_a_ticket_req_wi_07_2_b16b(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "VPN geht nicht").await;
    let artifact = format!("TK-{id}");
    let rest = doors::rest(
        &app,
        &f.member,
        command("work_items.checklists.store"),
        &json!({ "artifact": artifact, "text": "Zugang prüfen" }),
    )
    .await;
    assert_eq!(rest.0, 201, "{}", rest.1);
    let mcp = doors::tool(
        &app,
        &f.member,
        command("work_items.checklists.store"),
        &json!({ "artifact": artifact, "text": "Rückmeldung geben" }),
    )
    .await;
    assert_eq!(mcp.0, 201, "{}", mcp.1);
    let first = rest.1["id"].as_u64().expect("entry id");
    let (status, ticked) = both(
        &app,
        &f.member,
        "work_items.checklists.update",
        &json!({ "artifact": artifact, "entry_id": first, "done": true }),
    )
    .await;
    assert_eq!(status, 200, "{ticked}");
    assert_eq!(ticked["done"], true);
    // Who sees the space from above belongs to the team side, as for the
    // ticket's status and notes.
    let (status, shown) = both(
        &app,
        &f.above,
        "work_items.checklists.show",
        &json!({ "artifact": artifact }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!((shown["done"].as_u64(), shown["total"].as_u64()), (Some(1), Some(2)));
    assert_eq!(shown["may_write"], true);
    app.get(format!("/tickets/{id}"))
        .acting_as(&f.member)
        .await
        .assert_inertia()
        .equals("checklist.artifact", artifact.as_str())
        .equals("checklist.total", 2);
    Ok(())
}

#[laravel::test]
async fn the_requester_never_sees_the_checklist_of_their_ticket_req_wi_07_2_b16b(
    app: Application,
) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Drucker streikt").await;
    let artifact = format!("TK-{id}");
    let (status, _) = both(
        &app,
        &f.member,
        "work_items.checklists.store",
        &json!({ "artifact": artifact, "text": "Toner bestellen" }),
    )
    .await;
    assert_eq!(status, 201);
    let entry = app::bundles::work_items::ChecklistEntry::query()
        .first()
        .await?
        .expect("entry");
    // Same answer as for a ticket that does not exist: no hint it has one.
    for user in [&f.requester, &f.other] {
        for (name, input) in [
            ("work_items.checklists.show", json!({ "artifact": artifact })),
            (
                "work_items.checklists.store",
                json!({ "artifact": artifact, "text": "x" }),
            ),
            (
                "work_items.checklists.update",
                json!({ "artifact": artifact, "entry_id": entry.id, "done": true }),
            ),
            (
                "work_items.checklists.destroy",
                json!({ "artifact": artifact, "entry_id": entry.id }),
            ),
        ] {
            let (status, answer) = both(&app, user, name, &input).await;
            assert_eq!(status, 404, "{name}: {answer}");
        }
    }
    let (status, _) = both(
        &app,
        &f.member,
        "work_items.checklists.show",
        &json!({ "artifact": "TK-999999" }),
    )
    .await;
    assert_eq!(status, 404);
    app.get(format!("/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_inertia()
        .equals("checklist", Value::Null);
    Ok(())
}

#[laravel::test]
async fn a_space_without_work_items_has_no_ticket_checklists_req_wi_07_2_b16b(app: Application) -> laravel::Result<()> {
    let f = fixture().await?;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Konto gesperrt").await;
    set_switch(app::bundles::work_items::KEY, f.space.id, false).await?;
    let (status, answer) = both(
        &app,
        &f.member,
        "work_items.checklists.show",
        &json!({ "artifact": format!("TK-{id}") }),
    )
    .await;
    assert!(status >= 400, "{answer}");
    app.get(format!("/tickets/{id}"))
        .acting_as(&f.member)
        .await
        .assert_inertia()
        .equals("checklist", Value::Null);
    Ok(())
}
