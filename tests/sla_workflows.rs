//! Bundle `sla-workflows`, slice #47 (TKT-05.4, TKT-07, TKT-08): the central
//! catalog of request categories, edited only by holders of a role on the
//! root unit, read by everyone; a ticket's category sets its SLA deadline
//! and picks the flow it starts on. REST and MCP alike.

mod doors;
mod ticket_fixture;

use app::models::User;
use app::registry::Command;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use ticket_fixture::{Fixture, fixture, open_desk, ticket_id};

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

/// A member of the service team who holds a role on the root unit with the
/// catalog's key and the workflows' key.
async fn keeper(f: &Fixture) -> User {
    let team = app::spaces::Space::find(f.space.id).await.unwrap().unwrap().team_id;
    let team = app::org::OrgUnit::find(team).await.unwrap().unwrap();
    let user = ticket_fixture::join(&team, "Kim").await.unwrap();
    let root = app::org::load_tree().await.unwrap().root().expect("root");
    app::roles::give_root_role(
        "Katalogpflege",
        |entry| entry.key == "sla_workflows.manage" || entry.key == "workflows.manage",
        user.id,
        root,
    )
    .await
    .expect("role");
    user
}

fn always(minutes: u32) -> Value {
    json!({ "resolve_minutes": minutes, "clock": { "kind": "always" } })
}

fn flow(states: &[&str]) -> Value {
    let list: Vec<Value> = states
        .iter()
        .enumerate()
        .map(|(index, key)| {
            let category = if index == 0 {
                "todo"
            } else if index + 1 == states.len() {
                "done"
            } else {
                "in_progress"
            };
            json!({ "key": key, "label": key, "category": category })
        })
        .collect();
    let transitions: Vec<Value> = states
        .windows(2)
        .map(|pair| json!({ "key": format!("zu_{}", pair[1]), "label": pair[1], "from": [pair[0]], "to": pair[1] }))
        .collect();
    json!({ "states": list, "initial": states[0], "transitions": transitions })
}

async fn workflow(user: &User, key: &str, states: &[&str]) -> u64 {
    app::bundles::workflows::create(user.id, key, key, &flow(states))
        .await
        .expect("workflow")
        .id
}

// req: TKT-08.1
#[laravel::test]
async fn only_a_holder_of_the_central_role_edits_the_catalog(app: Application) {
    let f = fixture().await.unwrap();
    let keeper = keeper(&f).await;
    let store = command("sla_workflows.categories.store");
    let input = json!({ "name": "VPN-Zugang", "sla": always(60) });
    for user in [&f.member, &f.manager, &f.above] {
        let (status, body) = doors::rest(&app, user, store, &input).await;
        assert_eq!(
            (status, body["message"].as_str()),
            (403, Some("needs sla_workflows.manage on the root unit")),
            "user {}",
            user.id
        );
    }
    let (status, body) = doors::rest(&app, &keeper, store, &input).await;
    assert_eq!(status, 201, "{body}");
    let id = body["id"].as_u64().unwrap();
    let (status, _) = doors::tool(&app, &keeper, store, &json!({ "name": "Drucker", "sla": always(30) })).await;
    assert_eq!(status, 201, "MCP alike");
    assert_eq!(doors::rest(&app, &keeper, store, &input).await.0, 409, "a name once");
    let unknown = json!({ "name": "X", "workflow_id": 999_999, "sla": always(60) });
    let (status, body) = doors::rest(&app, &keeper, store, &unknown).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("workflow 999999 does not exist"))
    );
    let index = command("sla_workflows.categories.index");
    let rest = doors::rest(&app, &f.member, index, &json!({})).await;
    let mcp = doors::tool(&app, &f.member, index, &json!({})).await;
    assert_eq!(rest, mcp, "everyone reads the catalog, on both doors");
    let names: Vec<&str> = rest.1["categories"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["name"].as_str())
        .collect();
    assert_eq!(names, ["Drucker", "VPN-Zugang"]);
    assert_eq!(rest.1["categories"][1]["sla_text"], json!("1 Stunde rund um die Uhr"));
    let update = command("sla_workflows.categories.update");
    let changed = json!({ "category": id, "name": "VPN", "sla": always(90) });
    assert_eq!(doors::rest(&app, &f.member, update, &changed).await.0, 403);
    let (status, body) = doors::tool(&app, &keeper, update, &changed).await;
    assert_eq!((status, body["name"].clone()), (200, json!("VPN")), "{body}");
    let clash = json!({ "category": id, "name": "Drucker", "sla": always(90) });
    assert_eq!(doors::rest(&app, &keeper, update, &clash).await.0, 409);
    let destroy = command("sla_workflows.categories.destroy");
    assert_eq!(
        doors::rest(&app, &f.member, destroy, &json!({ "category": id }))
            .await
            .0,
        403
    );
    assert_eq!(
        doors::rest(&app, &keeper, destroy, &json!({ "category": id })).await.0,
        200
    );
    assert_eq!(
        doors::rest(&app, &keeper, destroy, &json!({ "category": id })).await.0,
        404
    );
}

async fn category(app: &Application, keeper: &User, name: &str, workflow: Option<u64>, sla: Value) -> u64 {
    let input = json!({ "name": name, "workflow_id": workflow, "sla": sla });
    let (status, body) = doors::rest(app, keeper, command("sla_workflows.categories.store"), &input).await;
    assert_eq!(status, 201, "{body}");
    body["id"].as_u64().unwrap()
}

async fn states_of(app: &Application, user: &User, ticket: u64) -> Vec<String> {
    let input = json!({ "artifact": format!("TK-{ticket}") });
    let (status, body) = doors::rest(app, user, command("workflows.documents.show"), &input).await;
    assert_eq!(status, 200, "{body}");
    body["states"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["key"].as_str().map(str::to_owned))
        .collect()
}

// req: TKT-05.4, TKT-07.2
#[laravel::test]
async fn a_category_sets_the_sla_deadline_and_the_flow_of_a_ticket(app: Application) {
    let f = fixture().await.unwrap();
    let keeper = keeper(&f).await;
    let tested = workflow(&keeper, "vpn", &["neu", "einrichtung", "test", "erledigt"]).await;
    let guest = workflow(&keeper, "vpn_gast", &["neu", "einrichtung", "erledigt"]).await;
    let vpn = category(&app, &keeper, "VPN-Zugang", Some(tested), always(16 * 60)).await;
    let guest_vpn = category(&app, &keeper, "VPN-Zugang für Gast", Some(guest), always(60)).await;
    open_desk(&app, &f).await;
    let id = ticket_id(&app, &f.requester, &f.space, "Gastzugang").await;
    let set = command("tickets.category.update");
    let input = |category: Value| json!({ "ticket_id": id, "category_id": category });
    assert_eq!(
        doors::rest(&app, &f.requester, set, &input(json!(guest_vpn))).await.0,
        403,
        "the team's"
    );
    let (status, body) = doors::rest(&app, &f.member, set, &input(json!(guest_vpn))).await;
    assert_eq!(status, 200, "{body}");
    let ticket = app::bundles::tickets::Ticket::find(id).await.unwrap().unwrap();
    let due = laravel::time::Timestamp::from_second(ticket.created_at.as_second() + 3_600).unwrap();
    assert_eq!(
        body["deadline"],
        json!({ "at": due.to_string(), "source": "sla" }),
        "counted from the arrival"
    );
    assert_eq!(body["category"]["name"], json!("VPN-Zugang für Gast"));
    assert_eq!(
        states_of(&app, &f.member, id).await,
        ["neu", "einrichtung", "erledigt"],
        "no test step"
    );
    let (status, body) = doors::tool(&app, &f.member, set, &input(json!(vpn))).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        states_of(&app, &f.member, id).await,
        ["neu", "einrichtung", "test", "erledigt"]
    );
    let requester_view = app
        .get(format!("/api/tickets/{id}"))
        .acting_as(&f.requester)
        .await
        .assert_ok()
        .json();
    assert!(requester_view.get("category").is_none() && requester_view.get("category_id").is_none());
    let (status, body) = doors::rest(&app, &f.member, set, &input(json!(999_999))).await;
    assert_eq!(
        (status, body["message"].as_str()),
        (422, Some("category 999999 does not exist"))
    );
    let (status, body) = doors::rest(&app, &f.member, set, &input(Value::Null)).await;
    assert_eq!(
        (status, body["deadline"].clone(), body["category"].clone()),
        (200, Value::Null, Value::Null)
    );
}

// req: TKT-08.1
#[laravel::test]
async fn the_catalog_page_offers_workflows_only_to_its_keepers(app: Application) {
    let f = fixture().await.unwrap();
    let keeper = keeper(&f).await;
    let id = workflow(&keeper, "vpn", &["neu", "fertig"]).await;
    category(&app, &keeper, "VPN-Zugang", Some(id), always(60)).await;
    let response = app.get("/sla-categories").acting_as(&keeper).await;
    let page = response.assert_ok().assert_inertia();
    page.component("sla/Index");
    assert_eq!(page.prop("may_manage").cloned(), Some(json!(true)));
    let offered = page.prop("workflows").and_then(Value::as_array).map(Vec::len);
    assert!(offered.is_some_and(|n| n >= 1), "the keeper chooses from the workflows");
    let response = app.get("/sla-categories").acting_as(&f.member).await;
    let page = response.assert_ok().assert_inertia();
    assert_eq!(page.prop("may_manage").cloned(), Some(json!(false)));
    assert_eq!(
        page.prop("workflows").cloned(),
        Some(json!([])),
        "no choice for a reader"
    );
    assert_eq!(
        page.prop("categories").map(|list| list[0]["name"].clone()),
        Some(json!("VPN-Zugang"))
    );
    app.get("/sla-categories").await.assert_redirect();
}

// req: TKT-08.1
#[laravel::test]
async fn the_keeper_chooses_from_every_workflow_by_name(app: Application) {
    let f = fixture().await.unwrap();
    let keeper = keeper(&f).await;
    let vpn = workflow(&keeper, "vpn", &["neu", "fertig"]).await;
    let enrolment = workflow(&keeper, "anmeldung", &["neu", "fertig"]).await;
    let response = app.get("/sla-categories").acting_as(&keeper).await;
    let page = response.assert_ok().assert_inertia();
    let offered = page
        .prop("workflows")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let names: Vec<&str> = offered.iter().filter_map(|row| row["name"].as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!((names.len(), &names), (offered.len(), &sorted), "{offered:?}");
    for (id, name) in [(vpn, "vpn"), (enrolment, "anmeldung")] {
        assert!(offered.contains(&json!({ "id": id, "name": name })), "{offered:?}");
    }
}
