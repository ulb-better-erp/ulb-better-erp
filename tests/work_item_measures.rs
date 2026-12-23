//! Bundle `work-items`, slice #24 (WI-09, WI-06): each work item belongs
//! to one team; work across teams becomes a measure with one work item per
//! team whose forecast follows the slowest part; a work item made from a
//! ticket and the ticket show each other. On REST and MCP alike.

mod doors;
mod ticket_fixture;

use app::bundles::gitlab_sync::models::WorkItem;
use app::bundles::work_items::{Measure, MeasurePart};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{Command, set_switch};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// Two teams Web and Data with a space each and work items, an institute
/// with one; a department head (lead of the root), the lead of Web only,
/// a plain member of Web and a member of the institute.
struct Org {
    head: User,
    web_lead: User,
    member: User,
    stranger: User,
    web_space: Space,
    web: WorkItem,
    web_other: WorkItem,
    data: WorkItem,
    hidden: WorkItem,
}

async fn kind(key: &str, isolated: bool) -> laravel::Result<OrgUnitKind> {
    create!(OrgUnitKind {
        key: key,
        label: key,
        isolated: isolated,
        owns_services: true
    })
    .await
}

async fn unit(parent: Option<&OrgUnit>, kind: &OrgUnitKind, name: &str) -> laravel::Result<OrgUnit> {
    create!(OrgUnit {
        parent_id: parent.map(|p| p.id),
        kind_id: kind.id,
        name: name
    })
    .await
}

async fn join(unit: &OrgUnit, manages: bool) -> laravel::Result<User> {
    let user = User::factory().create().await?;
    create!(OrgUnitMember {
        org_unit_id: unit.id,
        user_id: user.id
    })
    .await?;
    if manages {
        app::roles::give_root_role(app::roles::LEAD, |entry| !entry.root_only, user.id, unit.id).await?;
    }
    Ok(user)
}

static ISSUES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(9000);

async fn item(unit_id: u64, title: &str) -> laravel::Result<WorkItem> {
    let issue = ISSUES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    create!(WorkItem {
        org_unit_id: unit_id,
        gitlab_project_id: 101,
        gitlab_issue_id: Some(issue),
        gitlab_iid: Some(issue),
        title: title,
        state: "opened",
        web_url: None,
        gitlab_updated_at: None,
        sync_state: "synced"
    })
    .await
}

async fn space(team: &OrgUnit, name: &str) -> laravel::Result<Space> {
    create!(Space {
        team_id: team.id,
        name: name,
        class: "V2"
    })
    .await
}

async fn org() -> laravel::Result<Org> {
    let plain = kind("department", false).await?;
    let root = unit(None, &plain, "Abteilung").await?;
    let web = unit(Some(&root), &plain, "Team Web").await?;
    let data = unit(Some(&root), &plain, "Team Daten").await?;
    let institute = unit(Some(&root), &kind("institute", true).await?, "Institut").await?;
    let web_space = space(&web, "Web").await?;
    space(&data, "Daten").await?;
    Ok(Org {
        head: join(&root, true).await?,
        web_lead: join(&web, true).await?,
        member: join(&web, false).await?,
        stranger: join(&institute, false).await?,
        web_space,
        web: item(web.id, "Suchindex Web").await?,
        web_other: item(web.id, "Zweites Web").await?,
        data: item(data.id, "Suchindex Daten").await?,
        hidden: item(institute.id, "Institutsteil").await?,
    })
}

fn command(name: &str) -> &'static Command {
    app::registry::command(name).unwrap_or_else(|| panic!("{name} is registered"))
}

/// Calls `name` on both doors; asserts the same status, and the same
/// answer for a read. Only for reads, refusals and idempotent changes.
async fn both(app: &Application, user: &User, name: &str, input: &Value) -> (u16, Value) {
    let rest = doors::rest(app, user, command(name), input).await;
    let mcp = doors::tool(app, user, command(name), input).await;
    assert_eq!(rest.0, mcp.0, "{name}: REST {} MCP {}", rest.1, mcp.1);
    if rest.0 < 300 && command(name).method == app::registry::Method::Get {
        assert_eq!(rest.1, mcp.1, "{name}");
    }
    rest
}

async fn call(app: &Application, user: &User, name: &str, input: Value) -> (u16, Value) {
    doors::rest(app, user, command(name), &input).await
}

async fn start(app: &Application, user: &User, item: &WorkItem, title: &str) -> (u16, Value) {
    call(
        app,
        user,
        "work_items.measure.store",
        json!({ "item_id": item.id, "title": title }),
    )
    .await
}

async fn add(app: &Application, user: &User, item: &WorkItem, joining: &WorkItem) -> (u16, Value) {
    call(
        app,
        user,
        "work_items.measure.parts.store",
        json!({ "item_id": item.id, "item": joining.id }),
    )
    .await
}

async fn forecast(app: &Application, user: &User, item: &WorkItem, day: Value) -> (u16, Value) {
    call(
        app,
        user,
        "work_items.measure.update",
        json!({ "item_id": item.id, "forecast_on": day }),
    )
    .await
}

fn wi(item: &WorkItem) -> String {
    format!("WI-{}", item.id)
}

async fn close(item: &WorkItem) -> laravel::Result<()> {
    let mut item = item.clone();
    laravel::model::update!(item { state: "closed" }).await?;
    Ok(())
}

// One team per work item (WI-09) ----------------------------------------------

#[laravel::test]
async fn a_work_item_belongs_to_exactly_one_team(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    // The database keeps one team per work item: none is refused.
    let none = laravel::db::query!(
        "INSERT INTO work_items (org_unit_id, gitlab_project_id, title, state, sync_state, created_at, updated_at)
         VALUES (NULL, 101, 'Ohne Team', 'opened', 'pending', 0, 0)"
    )
    .statement()
    .await;
    assert!(none.is_err(), "a work item without a team was stored");
    // The page names the team.
    app.get(format!("/work-items/{}", org.web.id))
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("org_unit", format!("ORG-{}", org.web.org_unit_id))
        .equals("measure", Value::Null);
    Ok(())
}

// Measures (WI-09) -------------------------------------------------------------

#[laravel::test]
async fn a_measure_has_one_work_item_per_team_and_follows_the_slowest_part_req_wi_09_1_0d4c(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let (status, started) = start(&app, &org.head, &org.web, "  Neuer Suchindex  ").await;
    assert_eq!(status, 201, "{started}");
    assert_eq!(started["title"], "Neuer Suchindex");
    assert_eq!(started["forecast"]["state"], "unknown");
    assert_eq!(started["forecast"]["missing"], 1);
    let (status, joined) = add(&app, &org.head, &org.web, &org.data).await;
    assert_eq!(status, 201, "{joined}");
    let parts: Vec<&str> = joined["parts"]
        .as_array()
        .expect("parts")
        .iter()
        .filter_map(|part| part["item"].as_str())
        .collect();
    assert_eq!(parts, [wi(&org.web), wi(&org.data)]);
    assert_eq!(joined["parts"][1]["team"], format!("ORG-{}", org.data.org_unit_id));
    // A second work item of the same team, or one of another measure: refused alike on both doors.
    let (status, body) = both(
        &app,
        &org.head,
        "work_items.measure.parts.store",
        &json!({ "item_id": org.data.id, "item": org.web_other.id }),
    )
    .await;
    assert_eq!(
        (status, body["message"].as_str()),
        (409, Some("Die Maßnahme hat schon ein Arbeitspaket dieses Teams."))
    );
    let (status, _) = start(&app, &org.head, &org.data, "Zweite Maßnahme").await;
    assert_eq!(status, 409);
    assert_eq!(
        Measure::query().count().await?,
        1,
        "a refused start leaves no measure behind"
    );
    let (status, _) = both(
        &app,
        &org.head,
        "work_items.measure.parts.store",
        &json!({ "item_id": org.web.id, "item": org.data.id }),
    )
    .await;
    assert_eq!(status, 409);

    // The forecast: unknown while a part has none, then the slowest part's day.
    let (status, set) = forecast(&app, &org.head, &org.web, json!("2027-03-01")).await;
    assert_eq!(status, 200, "{set}");
    assert_eq!(
        set["forecast"],
        json!({ "state": "unknown", "date": null, "slowest": null, "missing": 1 })
    );
    forecast(&app, &org.head, &org.data, json!("2027-05-15")).await;
    let (_, shown) = both(
        &app,
        &org.member,
        "work_items.measure.show",
        &json!({ "item_id": org.web.id }),
    )
    .await;
    assert_eq!(
        shown["measure"]["forecast"],
        json!({ "state": "on", "date": "2027-05-15", "slowest": wi(&org.data), "missing": 0 })
    );
    // The slow part is done: the measure follows the next slowest.
    close(&org.data).await?;
    let (_, shown) = both(
        &app,
        &org.member,
        "work_items.measure.show",
        &json!({ "item_id": org.data.id }),
    )
    .await;
    assert_eq!(
        shown["measure"]["forecast"],
        json!({ "state": "on", "date": "2027-03-01", "slowest": wi(&org.web), "missing": 0 })
    );
    close(&org.web).await?;
    let (_, shown) = both(
        &app,
        &org.member,
        "work_items.measure.show",
        &json!({ "item_id": org.web.id }),
    )
    .await;
    assert_eq!(shown["measure"]["forecast"]["state"], "done");
    // A forecast taken back.
    let (status, set) = forecast(&app, &org.head, &org.web, Value::Null).await;
    assert_eq!((status, &set["parts"][0]["forecast_on"]), (200, &Value::Null));
    // The full page shows it.
    app.get(format!("/work-items/{}", org.web.id))
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("measure.title", "Neuer Suchindex")
        .equals("measure.parts.1.item", wi(&org.data))
        .equals("measure.parts.0.may_write", false)
        .equals("measure.hidden", 0);
    Ok(())
}

#[laravel::test]
async fn leaving_the_measure_removes_it_once_empty(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    start(&app, &org.head, &org.web, "Kurz").await;
    add(&app, &org.head, &org.web, &org.data).await;
    let (status, left) = call(
        &app,
        &org.head,
        "work_items.measure.destroy",
        json!({ "item_id": org.web.id }),
    )
    .await;
    assert_eq!(status, 200, "{left}");
    let (_, shown) = both(
        &app,
        &org.head,
        "work_items.measure.show",
        &json!({ "item_id": org.web.id }),
    )
    .await;
    assert_eq!(shown, json!({ "measure": null }));
    let (_, shown) = both(
        &app,
        &org.head,
        "work_items.measure.show",
        &json!({ "item_id": org.data.id }),
    )
    .await;
    assert_eq!(shown["measure"]["parts"].as_array().map(Vec::len), Some(1));
    assert_eq!(Measure::query().count().await?, 1);
    call(
        &app,
        &org.head,
        "work_items.measure.destroy",
        json!({ "item_id": org.data.id }),
    )
    .await;
    assert_eq!(Measure::query().count().await?, 0);
    assert_eq!(MeasurePart::query().count().await?, 0);
    Ok(())
}

#[laravel::test]
async fn bad_measure_changes_are_refused_alike_on_both_doors(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let none = "Das Arbeitspaket gehört zu keiner Maßnahme.";
    let cases = [
        (
            "work_items.measure.update",
            json!({ "item_id": org.web.id, "forecast_on": "2027-03-01" }),
            409,
            none,
        ),
        (
            "work_items.measure.destroy",
            json!({ "item_id": org.web.id }),
            409,
            none,
        ),
        (
            "work_items.measure.parts.store",
            json!({ "item_id": org.web.id, "item": org.data.id }),
            409,
            none,
        ),
        (
            "work_items.measure.store",
            json!({ "item_id": org.web.id, "title": "x".repeat(201) }),
            422,
            "",
        ),
    ];
    for (name, input, status, message) in cases {
        let (got, body) = both(&app, &org.head, name, &input).await;
        assert_eq!(got, status, "{name}: {body}");
        if !message.is_empty() {
            assert_eq!(body["message"], message, "{name}");
        }
    }
    let (status, _) = start(&app, &org.head, &org.web, "   ").await;
    assert_eq!(status, 422);
    start(&app, &org.head, &org.web, "Prognosen").await;
    for day in ["2027-02-30", "2027-13-01", "1999-01-01"] {
        let (status, body) = both(
            &app,
            &org.head,
            "work_items.measure.update",
            &json!({ "item_id": org.web.id, "forecast_on": day }),
        )
        .await;
        assert_eq!(status, 422, "{day}: {body}");
    }
    assert_eq!(
        MeasurePart::query().first().await?.and_then(|part| part.forecast_on),
        None
    );
    Ok(())
}

#[laravel::test]
async fn changing_a_measure_needs_the_write_key_on_every_team_it_touches(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    // A plain member reads but does not change; a stranger does not even see it.
    let (status, _) = both(
        &app,
        &org.member,
        "work_items.measure.store",
        &json!({ "item_id": org.web.id, "title": "Ohne Recht" }),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _) = both(
        &app,
        &org.stranger,
        "work_items.measure.show",
        &json!({ "item_id": org.web.id }),
    )
    .await;
    assert_eq!(status, 404);
    // The lead of Web starts one but cannot pull in Data's work.
    let (status, _) = start(&app, &org.web_lead, &org.web, "Nur Web").await;
    assert_eq!(status, 201);
    let (status, _) = both(
        &app,
        &org.web_lead,
        "work_items.measure.parts.store",
        &json!({ "item_id": org.web.id, "item": org.data.id }),
    )
    .await;
    assert_eq!(status, 403);
    // Hidden and unknown work items look alike.
    for joining in [org.hidden.id, 999_999] {
        let (status, body) = both(
            &app,
            &org.web_lead,
            "work_items.measure.parts.store",
            &json!({ "item_id": org.web.id, "item": joining }),
        )
        .await;
        assert_eq!(
            (status, body["message"].as_str()),
            (422, Some("Kein sichtbares Arbeitspaket mit dieser Nummer."))
        );
    }
    for name in ["work_items.measure.update", "work_items.measure.destroy"] {
        let input = json!({ "item_id": org.web.id, "forecast_on": null });
        let input = if name.ends_with("destroy") {
            json!({ "item_id": org.web.id })
        } else {
            input
        };
        let (status, _) = both(&app, &org.member, name, &input).await;
        assert_eq!(status, 403, "{name}");
    }
    // A part of another institute's team is counted, never shown; its day still counts.
    let measure = MeasurePart::query().first().await?.expect("part").measure_id;
    create!(MeasurePart {
        measure_id: measure,
        work_item_id: org.hidden.id,
        org_unit_id: org.hidden.org_unit_id,
        forecast_on: Some("2028-01-31".to_owned())
    })
    .await?;
    forecast(&app, &org.web_lead, &org.web, json!("2027-03-01")).await;
    let (_, shown) = both(
        &app,
        &org.member,
        "work_items.measure.show",
        &json!({ "item_id": org.web.id }),
    )
    .await;
    assert_eq!(shown["measure"]["hidden"], 1);
    assert_eq!(shown["measure"]["parts"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        shown["measure"]["forecast"],
        json!({ "state": "on", "date": "2028-01-31", "slowest": null, "missing": 0 })
    );
    assert_eq!(shown["measure"]["parts"][0]["may_write"], false);
    let (_, shown) = both(
        &app,
        &org.web_lead,
        "work_items.measure.show",
        &json!({ "item_id": org.web.id }),
    )
    .await;
    assert_eq!(shown["measure"]["parts"][0]["may_write"], true);
    Ok(())
}

#[laravel::test]
async fn the_bundle_switch_of_the_space_hides_the_measure(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    start(&app, &org.head, &org.web, "Abgeschaltet").await;
    set_switch(app::bundles::work_items::KEY, org.web_space.id, false).await?;
    let (status, _) = both(
        &app,
        &org.member,
        "work_items.measure.show",
        &json!({ "item_id": org.web.id }),
    )
    .await;
    assert_eq!(status, 403);
    Ok(())
}

// Work items made from a ticket (WI-06) ----------------------------------------

#[laravel::test]
async fn a_ticket_and_the_work_item_made_from_it_show_each_other(app: Application) -> laravel::Result<()> {
    let f = ticket_fixture::fixture().await?;
    ticket_fixture::open_desk(&app, &f).await;
    let ticket = ticket_fixture::ticket_id(&app, &f.requester, &f.space, "Drucker im Lesesaal").await;
    let made = item(f.space.team_id, "Drucker tauschen").await?;
    let wi = format!("WI-{}", made.id);
    let tk = format!("TK-{ticket}");
    app::references::link(f.member.id, &wi, &tk).await?.expect("linked");
    app.get(format!("/work-items/{}", made.id))
        .acting_as(&f.member)
        .await
        .assert_inertia()
        .equals("linked.0.other.id", tk.as_str());
    app.get(format!("/tickets/{ticket}"))
        .acting_as(&f.member)
        .await
        .assert_inertia()
        .equals("linked.0.other.id", wi.as_str());
    // The requester outside the team sees the ticket, never the team's work item.
    app.get(format!("/tickets/{ticket}"))
        .acting_as(&f.requester)
        .await
        .assert_inertia()
        .equals("linked", json!([]));
    Ok(())
}
