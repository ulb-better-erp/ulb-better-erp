//! Bundle `board` (#26, BRD-03, BRD-05): where a card stands once GitLab
//! changed its issue, the board version every write raises, and which
//! checklist entries a card counts. Own test program beside
//! `tests/board.rs`, with its own small fixture.

mod doors;

use app::bundles::gitlab_sync::models::WorkItem;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::registry::Command;
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// A team with its space, a lead who moves cards and two open work items.
struct Org {
    lead: User,
    space: Space,
    open: WorkItem,
    second: WorkItem,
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

static ISSUES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(7000);

async fn item(unit: &OrgUnit, title: &str, state: &str, in_gitlab: bool) -> laravel::Result<WorkItem> {
    let issue = ISSUES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    create!(WorkItem {
        org_unit_id: unit.id,
        gitlab_project_id: 101,
        gitlab_issue_id: in_gitlab.then_some(issue),
        gitlab_iid: in_gitlab.then_some(issue),
        title: title,
        state: state,
        web_url: None,
        gitlab_updated_at: None,
        sync_state: if in_gitlab { "synced" } else { "pending" }
    })
    .await
}

async fn org() -> laravel::Result<Org> {
    let plain = kind("department", false).await?;
    let root = unit(None, &plain, "Organisation").await?;
    let team = unit(Some(&root), &plain, "Team Web").await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Web",
        class: "V2"
    })
    .await?;
    Ok(Org {
        lead: join(&team, true).await?,
        open: item(&team, "Suchindex", "opened", true).await?,
        second: item(&team, "Normdaten", "opened", true).await?,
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

async fn board(app: &Application, user: &User, space: &Space) -> Value {
    let (status, shown) = both(app, user, "board.show", &json!({ "space_id": space.id })).await;
    assert_eq!(status, 200, "{shown}");
    shown
}

/// Column name, then the card ids of each part in the first lane.
fn layout(board: &Value) -> Vec<(String, Vec<Vec<u64>>)> {
    assert_eq!(
        board["lanes"][0]["fields"].as_array().map(Vec::len),
        board["columns"].as_array().map(Vec::len),
        "one field per column"
    );
    board["columns"]
        .as_array()
        .expect("columns")
        .iter()
        .zip(board["lanes"][0]["fields"].as_array().expect("fields"))
        .map(|(column, field)| {
            let parts = field["parts"]
                .as_array()
                .expect("parts")
                .iter()
                .map(|part| {
                    part["cards"]
                        .as_array()
                        .expect("cards")
                        .iter()
                        .filter_map(|card| card["id"].as_u64())
                        .collect()
                })
                .collect();
            (column["name"].as_str().unwrap_or_default().to_owned(), parts)
        })
        .collect()
}

fn column_id(board: &Value, name: &str) -> u64 {
    board["columns"]
        .as_array()
        .expect("columns")
        .iter()
        .find(|column| column["name"] == name)
        .and_then(|column| column["id"].as_u64())
        .unwrap_or_else(|| panic!("column {name}"))
}

async fn move_card(app: &Application, user: &User, item: &WorkItem, column: u64, part: &str) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("board.cards.move"),
        &json!({ "item_id": item.id, "column_id": column, "part": part }),
    )
    .await
}

#[laravel::test]
async fn a_card_shows_where_gitlab_puts_it_and_counts_only_its_own_checklist_req_brd_05_3_79e2(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let start = shown["version"].as_i64().expect("version");
    let progress = column_id(&shown, "In Arbeit");
    let (status, moved) = move_card(&app, &org.lead, &org.open, progress, "doing").await;
    assert_eq!(status, 200, "{moved}");
    // A card that is not done stands in the first part of a split column.
    let shown = board(&app, &org.lead, &org.space).await;
    assert_eq!(layout(&shown)[1].1, vec![vec![org.open.id], vec![]]);
    // Every write locks the board and raises its version, so two writers
    // run one after the other.
    assert_eq!(shown["version"].as_i64(), Some(start + 1));
    move_card(&app, &org.lead, &org.second, progress, "done").await;
    assert_eq!(
        board(&app, &org.lead, &org.space).await["version"].as_i64(),
        Some(start + 2)
    );
    // GitLab closes the issue (the item is synced): the card follows
    // GitLab into the done column, whatever the board stored before.
    let id = org.open.id;
    laravel::db::query!("UPDATE work_items SET state = 'closed' WHERE id = {id}")
        .statement()
        .await?;
    let shown = board(&app, &org.lead, &org.space).await;
    assert!(layout(&shown)[2].1[0].contains(&org.open.id), "{:?}", layout(&shown));
    assert_eq!(layout(&shown)[1].1, vec![vec![], vec![org.second.id]]);
    // A checklist entry of another artifact type with the same number is
    // not the card's.
    for (prefix, position, done) in [("WI", 0, true), ("REQ", 0, true), ("REQ", 1, false)] {
        create!(app::bundles::work_items::ChecklistEntry {
            artifact_prefix: prefix,
            artifact_number: org.second.id,
            position: position,
            text: "Schritt",
            done: done
        })
        .await?;
    }
    let shown = board(&app, &org.lead, &org.space).await;
    assert_eq!(
        shown["lanes"][0]["fields"][1]["parts"][1]["cards"][0]["checklist"],
        json!([1, 1])
    );
    Ok(())
}
