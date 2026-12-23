//! Bundle `work-items`, slice #22 (WI-01, WI-08, WI-11): the cards of a
//! space's work items, the full page with thread, details, GitLab and
//! files, and the files of a work item on REST and MCP alike. The detail
//! mode is the browser's (resources/js/work-items/detailMode.test.ts,
//! e2e/tests/work-items.spec.ts).

mod doors;

use app::bundles::gitlab_sync::models::WorkItem;
use app::bundles::work_items::WorkItemFile;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::{Command, set_switch};
use app::spaces::Space;
use laravel::model::create;
use laravel::storage;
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
        older,
        space,
    })
}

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

fn attach_input(item: &WorkItem, name: &str) -> Value {
    json!({ "item_id": item.id, "name": name, "content": ulb_bundle_files::encode(b"Hallo") })
}

// Cards and short info (WI-01) ----------------------------------------------

#[laravel::test]
async fn the_cards_show_the_teams_work_items_newest_first(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    app.get(format!("/work-items/spaces/{}", org.space.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("work-items/Index")
        .equals("space.name", "Web")
        .equals("items.0.id", format!("WI-{}", org.item.id))
        .equals("items.0.title", "Suchindex")
        .equals("items.0.state_label", "offen")
        .equals("items.0.web_url", "https://gitlab.example.test/ulb/web/-/issues/7")
        .equals("items.1.id", format!("WI-{}", org.older.id))
        .equals("items.1.state_label", "erledigt")
        .missing("items.2");
    app.get(format!("/work-items/spaces/{}", org.space.id))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
    Ok(())
}

// Full page (WI-08) ---------------------------------------------------------

#[laravel::test]
async fn the_full_page_shows_thread_details_gitlab_and_files_req_wi_11_1_4734(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    both(
        &app,
        &org.lead,
        "work_items.files.store",
        &attach_input(&org.item, "Notiz.txt"),
    )
    .await;
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.member)
        .await
        .assert_ok()
        .assert_inertia()
        .component("work-items/Show")
        .equals("item.title", "Suchindex")
        .equals("org_unit", format!("ORG-{}", org.item.org_unit_id))
        .equals("space.name", "Web")
        .equals("thread", true)
        .equals("chat.space_id", org.space.id)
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
        )
        .equals("delivery.id", format!("WI-{}", org.item.id))
        .equals("files.0.name", "Notiz.txt")
        .equals("files_refused", Value::Null)
        .equals("may_attach", false);
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals("may_attach", true);
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
    app.get("/work-items/999999")
        .acting_as(&org.member)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn without_a_space_the_page_names_why_thread_and_files_are_missing(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    // The spaceless team's unit is visible to the lead's team? Not as a
    // member of another team: use a member of the root instead.
    let root = OrgUnit::find(
        OrgUnit::find(org.spaceless.org_unit_id)
            .await?
            .and_then(|unit| unit.parent_id)
            .unwrap_or_default(),
    )
    .await?
    .expect("root");
    let above = join(&root, false).await?;
    app.get(format!("/work-items/{}", org.spaceless.id))
        .acting_as(&above)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("space", Value::Null)
        .equals("thread", false)
        .equals("chat", Value::Null)
        .equals("files", Value::Null)
        .equals("may_attach", false)
        .equals(
            "files_refused",
            "Das Team dieses Arbeitspakets hat keinen Raum, also keinen Ort für Dateien.",
        );
    let (status, body) = both(
        &app,
        &above,
        "work_items.files.index",
        &json!({ "item_id": org.spaceless.id }),
    )
    .await;
    assert_eq!(status, 409, "{body}");
    Ok(())
}

// Files of a work item, both doors -------------------------------------------

#[laravel::test]
async fn a_lead_attaches_files_that_members_list_on_both_doors(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let (status, created) = both(
        &app,
        &org.lead,
        "work_items.files.store",
        &attach_input(&org.item, "a.txt"),
    )
    .await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["name"], "a.txt");
    assert_eq!(created["space_id"], org.space.id);
    assert!(created.get("uploaded_by").is_none(), "no person: {created}");
    let file = app::bundles::files::SpaceFile::find(created["id"].as_u64().expect("id"))
        .await?
        .expect("row");
    assert_eq!(file.origin, "work-item");
    let (status, listed) = both(
        &app,
        &org.member,
        "work_items.files.index",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert_eq!(status, 200);
    let names: Vec<&str> = listed["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter_map(|file| file["name"].as_str())
        .collect();
    // REST and MCP each attached one: newest first, each row its own file.
    assert_eq!(names, ["a.txt", "a.txt"]);
    let ids: Vec<u64> = listed["files"]
        .as_array()
        .expect("files")
        .iter()
        .filter_map(|file| file["id"].as_u64())
        .collect();
    assert!(ids.len() == 2 && ids[0] > ids[1], "newest first: {ids:?}");
    assert_eq!(
        listed["files"][0]["url"],
        format!("/files/spaces/{}/{}", org.space.id, listed["files"][0]["id"])
    );
    // Another work item of the team has none of them.
    let (_, other) = both(
        &app,
        &org.member,
        "work_items.files.index",
        &json!({ "item_id": org.older.id }),
    )
    .await;
    assert_eq!(other["files"], json!([]));
    assert_eq!(WorkItemFile::query().count().await?, 2);
    // A link to a file of another space (a moved team, a bad import) is
    // never shown: the files come only from the item's own space.
    let elsewhere = create!(Space {
        team_id: org.spaceless.org_unit_id,
        name: "Anderswo",
        class: "V2"
    })
    .await?;
    let foreign = create!(app::bundles::files::SpaceFile {
        space_id: elsewhere.id,
        name: "fremd.txt",
        size: 5_u64,
        content_type: "text/plain",
        origin: "work-item",
        uploaded_by: org.lead.id
    })
    .await?;
    create!(WorkItemFile {
        work_item_id: org.item.id,
        space_file_id: foreign.id
    })
    .await?;
    let (_, after) = both(
        &app,
        &org.member,
        "work_items.files.index",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert_eq!(after["files"], listed["files"]);
    Ok(())
}

#[laravel::test]
async fn attaching_needs_the_upload_right_and_a_visible_work_item(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    let (status, body) = both(
        &app,
        &org.member,
        "work_items.files.store",
        &attach_input(&org.item, "a.txt"),
    )
    .await;
    assert_eq!(status, 403, "{body}");
    let (status, _) = both(
        &app,
        &org.stranger,
        "work_items.files.store",
        &attach_input(&org.item, "a.txt"),
    )
    .await;
    assert_eq!(status, 404);
    let (status, _) = both(
        &app,
        &org.stranger,
        "work_items.files.index",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert_eq!(status, 404);
    // The right comes before the content: a member learns nothing about it.
    let bad = json!({ "item_id": org.item.id, "name": "a.txt", "content": "not base64!" });
    let (status, _) = both(&app, &org.member, "work_items.files.store", &bad).await;
    assert_eq!(status, 403);
    let (status, _) = both(&app, &org.lead, "work_items.files.store", &bad).await;
    assert_eq!(status, 422);
    assert_eq!(WorkItemFile::query().count().await?, 0);
    Ok(())
}

// Switches ------------------------------------------------------------------

#[laravel::test]
async fn files_switched_off_in_the_space_leave_the_work_item_without_files(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("local")?;
    let org = org().await?;
    set_switch("files", org.space.id, false).await?;
    let (status, body) = both(
        &app,
        &org.lead,
        "work_items.files.store",
        &attach_input(&org.item, "a.txt"),
    )
    .await;
    assert_eq!(status, 409, "{body}");
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.lead)
        .await
        .assert_ok()
        .assert_inertia()
        .equals("files", Value::Null)
        .equals(
            "files_refused",
            "Dateien sind im Raum dieses Arbeitspakets ausgeschaltet.",
        )
        .equals("thread", true);
    set_switch("chat", org.space.id, false).await?;
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .equals("thread", false)
        .equals("chat", Value::Null);
    Ok(())
}

#[laravel::test]
async fn the_bundle_switched_off_in_the_space_hides_cards_page_and_files(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    set_switch("work-items", org.space.id, false).await?;
    app.get(format!("/work-items/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    app.get(format!("/work-items/{}", org.item.id))
        .acting_as(&org.lead)
        .await
        .assert_not_found();
    let (status, _) = both(
        &app,
        &org.lead,
        "work_items.files.index",
        &json!({ "item_id": org.item.id }),
    )
    .await;
    assert!(status == 403 || status == 404, "{status}");
    Ok(())
}
