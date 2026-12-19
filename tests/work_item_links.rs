//! Bundle `work-items`, slice #23 (WI-04, WI-05, WI-07): links between
//! work items, checklists of artifacts and the flow from the history, on
//! REST and MCP alike, and what the pages show of them.

mod doors;

use app::bundles::gitlab_sync::models::WorkItem;
use app::bundles::work_items::{ChecklistEntry, WorkItemLink};
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{Command, set_switch};
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// A team with its space and two work items, a lead (holds
/// `files.upload`), a plain member, a team without a space and its work
/// item, and a member of an isolated institute who sees none of it.
struct Org {
    lead: User,
    member: User,
    stranger: User,
    space: Space,
    item: WorkItem,
    older: WorkItem,
    spaceless: WorkItem,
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

static ISSUES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(5000);

async fn item(unit: &OrgUnit, title: &str, state: &str) -> laravel::Result<WorkItem> {
    let issue = ISSUES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    create!(WorkItem {
        org_unit_id: unit.id,
        gitlab_project_id: 101,
        gitlab_issue_id: Some(issue),
        gitlab_iid: Some(issue),
        title: title,
        state: state,
        web_url: Some("https://gitlab.example.test/ulb/web/-/issues/7".to_owned()),
        gitlab_updated_at: None,
        sync_state: "synced"
    })
    .await
}

async fn org() -> laravel::Result<Org> {
    let plain = kind("department", false).await?;
    let root = unit(None, &plain, "Organisation").await?;
    let team = unit(Some(&root), &plain, "Team Web").await?;
    let other = unit(Some(&root), &plain, "Team ohne Raum").await?;
    let institute = unit(Some(&root), &kind("institute", true).await?, "Institut").await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Web",
        class: "V2"
    })
    .await?;
    let older = item(&team, "Katalogexport", "closed").await?;
    Ok(Org {
        lead: join(&team, true).await?,
        member: join(&team, false).await?,
        stranger: join(&institute, false).await?,
        item: item(&team, "Suchindex", "opened").await?,
        spaceless: item(&other, "Ohne Raum", "opened").await?,
        hidden: item(&institute, "Fremd", "opened").await?,
        older,
        space,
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

fn link_input(item: &WorkItem, to: &WorkItem, kind: &str) -> Value {
    json!({ "item_id": item.id, "to": to.id, "kind": kind })
}

fn kinds(listed: &Value) -> Vec<(String, String)> {
    listed["links"]
        .as_array()
        .expect("links")
        .iter()
        .map(|link| {
            (
                link["kind"].as_str().unwrap_or_default().to_owned(),
                link["other"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

// Links (WI-05) ---------------------------------------------------------------

#[laravel::test]
async fn links_read_from_both_sides_and_a_blocked_card_shows_it_req_wi_05_1_8379(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    // The open item blocks the closed one: the closed one is blocked.
    let (status, created) = doors::rest(
        &app,
        &org.lead,
        command("work_items.links.store"),
        &link_input(&org.item, &org.older, "blocks"),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["kind"], "blocks");
    assert_eq!(created["other"], format!("WI-{}", org.older.id));
    // The same link again, made from the other side, on both doors: a duplicate.
    let (status, _) = both(
        &app,
        &org.lead,
        "work_items.links.store",
        &link_input(&org.older, &org.item, "is_blocked_by"),
    )
    .await;
    assert_eq!(status, 409);
    assert_eq!(WorkItemLink::query().count().await?, 1);
    let (_, from_blocker) = both(
        &app,
        &org.member,
        "work_items.links.index",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert_eq!(
        kinds(&from_blocker),
        [("blocks".to_owned(), format!("WI-{}", org.older.id))]
    );
    assert_eq!(from_blocker["blocked"], false);
    let (_, from_blocked) = both(
        &app,
        &org.member,
        "work_items.links.index",
        &json!({ "item_id": org.older.id }),
    )
    .await;
    assert_eq!(
        kinds(&from_blocked),
        [("is_blocked_by".to_owned(), format!("WI-{}", org.item.id))]
    );
    assert_eq!(from_blocked["blocked"], true);
    app.get(format!("/work-items/spaces/{}", org.space.id))
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("items.0.blocked", false)
        .equals("items.1.blocked", true);
    app.get(format!("/work-items/{}", org.older.id))
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("links.blocked", true)
        .equals("links.links.0.kind", "is_blocked_by")
        .equals("link_kinds", json!(["blocks", "is_blocked_by", "relates_to"]));
    Ok(())
}

#[laravel::test]
async fn a_closed_blocker_blocks_no_more_req_wi_05_2_048e(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let (status, _) = doors::tool(
        &app,
        &org.lead,
        command("work_items.links.store"),
        &link_input(&org.item, &org.older, "is_blocked_by"),
    )
    .await;
    assert_eq!(status, 201);
    // The closed item blocks the open one: no hint.
    let (_, listed) = both(
        &app,
        &org.member,
        "work_items.links.index",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert_eq!(
        kinds(&listed),
        [("is_blocked_by".to_owned(), format!("WI-{}", org.older.id))]
    );
    assert_eq!(listed["blocked"], false);
    Ok(())
}

#[laravel::test]
async fn bad_links_are_refused_alike_on_both_doors(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let cases = [
        (link_input(&org.item, &org.item, "relates_to"), 422),
        (link_input(&org.item, &org.older, "duplicates"), 422),
        // A work item of another team the lead does not see.
        (
            json!({ "item_id": org.item.id, "to": org.hidden.id, "kind": "relates_to" }),
            422,
        ),
        (
            json!({ "item_id": org.item.id, "to": 999_999, "kind": "relates_to" }),
            422,
        ),
    ];
    for (input, expected) in cases {
        let (status, body) = both(&app, &org.lead, "work_items.links.store", &input).await;
        assert_eq!(status, expected, "{input}: {body}");
    }
    let (status, _) = doors::rest(
        &app,
        &org.lead,
        command("work_items.links.store"),
        &link_input(&org.item, &org.older, "blocks"),
    )
    .await;
    assert_eq!(status, 201);
    let (status, body) = both(
        &app,
        &org.lead,
        "work_items.links.store",
        &link_input(&org.older, &org.item, "blocks"),
    )
    .await;
    assert_eq!(status, 422, "a block both ways: {body}");
    assert_eq!(WorkItemLink::query().count().await?, 1);
    Ok(())
}

#[laravel::test]
async fn changing_links_needs_the_write_key_and_hides_hidden_items(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let (status, _) = both(
        &app,
        &org.member,
        "work_items.links.store",
        &link_input(&org.item, &org.older, "relates_to"),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _) = both(
        &app,
        &org.stranger,
        "work_items.links.store",
        &link_input(&org.item, &org.older, "relates_to"),
    )
    .await;
    assert_eq!(status, 404);
    let (status, _) = both(
        &app,
        &org.stranger,
        "work_items.links.index",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert_eq!(status, 404);
    // A link to an item the reader cannot see is left out for them.
    create!(WorkItemLink {
        from_item_id: org.item.id.min(org.hidden.id),
        to_item_id: org.item.id.max(org.hidden.id),
        kind: "relates"
    })
    .await?;
    let (_, listed) = both(
        &app,
        &org.member,
        "work_items.links.index",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert_eq!(listed["links"], json!([]));
    let link = WorkItemLink::query().first().await?.expect("link");
    let destroy = json!({ "item_id": org.item.id, "link_id": link.id });
    let (status, _) = both(&app, &org.member, "work_items.links.destroy", &destroy).await;
    assert_eq!(status, 403);
    // Another work item's link is not reached through this one.
    let (status, _) = both(
        &app,
        &org.lead,
        "work_items.links.destroy",
        &json!({ "item_id": org.older.id, "link_id": link.id }),
    )
    .await;
    assert_eq!(status, 404);
    let rest = doors::rest(&app, &org.lead, command("work_items.links.destroy"), &destroy).await;
    assert_eq!(rest.0, 200, "{}", rest.1);
    assert_eq!(WorkItemLink::query().count().await?, 0);
    Ok(())
}

// Checklists (WI-04) ----------------------------------------------------------

#[laravel::test]
async fn a_lead_keeps_a_checklist_that_members_read_req_wi_07_1_2bd8(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let artifact = format!("WI-{}", org.item.id);
    for text in ["Tests schreiben", "  Doku  "] {
        let rest = doors::rest(
            &app,
            &org.lead,
            command("work_items.checklists.store"),
            &json!({ "artifact": artifact, "text": text }),
        )
        .await;
        assert_eq!(rest.0, 201, "{}", rest.1);
    }
    let mcp = doors::tool(
        &app,
        &org.lead,
        command("work_items.checklists.store"),
        &json!({ "artifact": artifact, "text": "Review" }),
    )
    .await;
    assert_eq!(mcp.0, 201, "{}", mcp.1);
    let first = ChecklistEntry::query()
        .order_by(ChecklistEntry::id)
        .first()
        .await?
        .expect("entry");
    let (status, ticked) = both(
        &app,
        &org.lead,
        "work_items.checklists.update",
        &json!({ "artifact": artifact, "entry_id": first.id, "done": true }),
    )
    .await;
    assert_eq!(status, 200, "{ticked}");
    assert_eq!(ticked["done"], true);
    assert_eq!(ticked["text"], "Tests schreiben");
    let (status, shown) = both(
        &app,
        &org.member,
        "work_items.checklists.show",
        &json!({ "artifact": artifact }),
    )
    .await;
    assert_eq!(status, 200);
    let texts: Vec<&str> = shown["entries"]
        .as_array()
        .expect("entries")
        .iter()
        .filter_map(|entry| entry["text"].as_str())
        .collect();
    assert_eq!(texts, ["Tests schreiben", "Doku", "Review"]);
    assert_eq!((shown["done"].as_u64(), shown["total"].as_u64()), (Some(1), Some(3)));
    assert_eq!(shown["may_write"], false);
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals("checklist.total", 3)
        .equals("checklist.may_write", true);
    let destroy = json!({ "artifact": artifact, "entry_id": first.id });
    let (status, _) = doors::tool(&app, &org.lead, command("work_items.checklists.destroy"), &destroy).await;
    assert_eq!(status, 200);
    let (status, _) = both(&app, &org.lead, "work_items.checklists.destroy", &destroy).await;
    assert_eq!(status, 404, "gone on both doors");
    assert_eq!(ChecklistEntry::query().count().await?, 2);
    Ok(())
}

#[laravel::test]
async fn checklists_refuse_bad_texts_strangers_and_foreign_entries(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let artifact = format!("WI-{}", org.item.id);
    for (input, expected) in [
        (json!({ "artifact": artifact, "text": "   " }), 422),
        (json!({ "artifact": artifact, "text": "a\nb" }), 422),
        (json!({ "artifact": "XX-1", "text": "a" }), 404),
        (json!({ "artifact": "kein", "text": "a" }), 404),
    ] {
        let (status, body) = both(&app, &org.lead, "work_items.checklists.store", &input).await;
        assert_eq!(status, expected, "{input}: {body}");
    }
    let (status, _) = both(
        &app,
        &org.member,
        "work_items.checklists.store",
        &json!({ "artifact": artifact, "text": "a" }),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _) = both(
        &app,
        &org.stranger,
        "work_items.checklists.show",
        &json!({ "artifact": artifact }),
    )
    .await;
    assert_eq!(status, 404);
    let entry = create!(ChecklistEntry {
        artifact_prefix: "WI",
        artifact_number: org.older.id,
        position: 0,
        text: "fremd",
        done: false
    })
    .await?;
    let (status, _) = both(
        &app,
        &org.lead,
        "work_items.checklists.update",
        &json!({ "artifact": artifact, "entry_id": entry.id, "done": true }),
    )
    .await;
    assert_eq!(status, 404, "an entry is reached only through its own artifact");
    assert_eq!(ChecklistEntry::query().count().await?, 1);
    Ok(())
}

// Flow (WI-07) ----------------------------------------------------------------

#[laravel::test]
async fn the_flow_counts_time_per_state_from_the_history_req_wi_04_3_9f9f(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let opened = json!({ "title": "Suchindex", "state": "opened" });
    let renamed = json!({ "title": "Suchindex neu", "state": "opened" });
    let closed = json!({ "title": "Suchindex neu", "state": "closed" });
    for (action, before, after, at) in [
        ("created", None, &opened, 1_000_000_i64),
        // A new title leaves the column as it was: no step.
        ("updated", Some(&opened), &renamed, 1_500_000),
        ("updated", Some(&renamed), &closed, 4_600_000),
    ] {
        app::bundles::gitlab_sync::items::append(ulb_core::events::NewEvent {
            artifact: app::bundles::gitlab_sync::items::ref_id(org.item.id)?,
            actor: ulb_core::events::Actor::System,
            action: action.to_owned(),
            source: ulb_core::events::GITLAB.to_owned(),
            occurred_at_ms: Some(at),
            external_id: Some(format!("test/{action}/{at}")),
            before: before.cloned(),
            after: Some(after.clone()),
            scope: None,
        })
        .await?;
    }
    let (status, flow) = both(&app, &org.member, "work_items.flow", &json!({ "item_id": org.item.id })).await;
    assert_eq!(status, 200, "{flow}");
    assert_eq!(
        flow["per_column"],
        json!([{ "column": "opened", "ms": 3_600_000 }, { "column": "closed", "ms": 0 }])
    );
    assert_eq!(flow["flow_ms"], 3_600_000);
    assert_eq!(flow["waiting_ms"], 0);
    assert_eq!(flow["efficiency_percent"], 100);
    assert_eq!(flow["done"], true);
    let (status, _) = both(
        &app,
        &org.stranger,
        "work_items.flow",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert_eq!(status, 404);
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.member)
        .await
        .assert_inertia()
        .equals("flow.flow_ms", 3_600_000)
        .equals(
            "panels",
            json!([
                "thread",
                "details",
                "gitlab",
                "files",
                "links",
                "measure",
                "checklist",
                "history"
            ]),
        );
    Ok(())
}

// Switches ----------------------------------------------------------------------

#[laravel::test]
async fn the_bundle_switch_of_the_space_hides_links_checklist_and_flow(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    set_switch("work-items", org.space.id, false).await?;
    let artifact = format!("WI-{}", org.item.id);
    for (name, input) in [
        ("work_items.links.index", json!({ "item_id": org.item.id })),
        ("work_items.flow", json!({ "item_id": org.item.id })),
        ("work_items.checklists.show", json!({ "artifact": artifact })),
    ] {
        let (status, body) = both(&app, &org.lead, name, &input).await;
        assert!(status == 403 || status == 404, "{name}: {status} {body}");
    }
    Ok(())
}

#[laravel::test]
async fn a_work_item_without_a_space_keeps_its_checklist(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let root = OrgUnit::find(
        OrgUnit::find(org.spaceless.org_unit_id)
            .await?
            .and_then(|unit| unit.parent_id)
            .unwrap_or_default(),
    )
    .await?
    .expect("root");
    let lead = join(&root, true).await?;
    let artifact = format!("WI-{}", org.spaceless.id);
    let (status, body) = doors::rest(
        &app,
        &lead,
        command("work_items.checklists.store"),
        &json!({ "artifact": artifact, "text": "a" }),
    )
    .await;
    assert_eq!(status, 201, "{body}");
    let (_, shown) = both(
        &app,
        &lead,
        "work_items.checklists.show",
        &json!({ "artifact": artifact }),
    )
    .await;
    assert_eq!(shown["total"], 1);
    Ok(())
}
