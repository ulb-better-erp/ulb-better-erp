//! Bundle `board`, slice #26 (BRD-03, BRD-04, BRD-05): a space's Kanban
//! board with sub-columns and WIP limits, cards moved on REST and MCP
//! alike, the GitLab state following done columns. The pure rules are
//! tested in `crates/bundles/board/src/lib_tests.rs`.

mod doors;

use app::bundles::board::{Board, BoardColumn};
use app::bundles::gitlab_sync::models::WorkItem;
use app::events::log::ArtifactEvent;
use app::models::User;
use app::org::{OrgUnit, OrgUnitKind, OrgUnitMember};
use app::outbox::OutboxEntry;
use app::registry::Command;
use app::spaces::Space;
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

/// A team with its space and three work items (two open, one closed), a
/// lead (moves cards, sets up columns), a plain member and a member of an
/// isolated institute.
struct Org {
    lead: User,
    member: User,
    stranger: User,
    space: Space,
    team: OrgUnit,
    open: WorkItem,
    second: WorkItem,
    closed: WorkItem,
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
    let institute = unit(Some(&root), &kind("institute", true).await?, "Institut").await?;
    let space = create!(Space {
        team_id: team.id,
        name: "Web",
        class: "V2"
    })
    .await?;
    Ok(Org {
        lead: join(&team, true).await?,
        member: join(&team, false).await?,
        stranger: join(&institute, false).await?,
        closed: item(&team, "Altlast", "closed", true).await?,
        open: item(&team, "Suchindex", "opened", true).await?,
        second: item(&team, "Normdaten", "opened", true).await?,
        space,
        team,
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

/// The card ids of each part of `parts`.
fn card_ids(parts: &Value) -> Vec<Vec<u64>> {
    parts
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
        .collect()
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
async fn each_space_has_one_board_with_ready_in_progress_and_done_req_brd_05_3_79e2(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    for (position, done) in [(0, true), (1, false)] {
        create!(app::bundles::work_items::ChecklistEntry {
            artifact_prefix: "WI",
            artifact_number: org.open.id,
            position: position,
            text: "Schritt",
            done: done
        })
        .await?;
    }
    let shown = board(&app, &org.member, &org.space).await;
    // Cards carry their checklist progress for the normal density (#284).
    let cards = &shown["lanes"][0]["fields"][0]["parts"][0]["cards"];
    assert_eq!(
        (cards[1]["id"].as_u64(), &cards[1]["checklist"]),
        (Some(org.open.id), &json!([1, 2]))
    );
    assert_eq!(cards[0]["checklist"], json!([0, 0]));
    assert_eq!(
        layout(&shown),
        [
            ("Bereit".to_owned(), vec![vec![org.second.id, org.open.id]]),
            ("In Arbeit".to_owned(), vec![vec![], vec![]]),
            ("Erledigt".to_owned(), vec![vec![org.closed.id]]),
        ]
    );
    let progress = &shown["columns"][1];
    let labels: Vec<&str> = progress["parts"]
        .as_array()
        .expect("parts")
        .iter()
        .filter_map(|part| part["label"].as_str())
        .collect();
    assert_eq!(labels, ["in Arbeit", "fertig"]);
    assert_eq!(
        (progress["wip"].as_str(), progress["over"].as_bool()),
        (Some("0 von 3"), Some(false))
    );
    assert_eq!(
        (shown["may_move"].as_bool(), shown["may_manage"].as_bool()),
        (Some(false), Some(false))
    );
    assert_eq!(shown["space"]["name"], "Web");
    // Read again: still one board with three columns.
    board(&app, &org.lead, &org.space).await;
    assert_eq!(Board::query().count().await?, 1);
    assert_eq!(BoardColumn::query().count().await?, 3);
    assert_eq!(
        (
            shown["lanes"][0]["name"].as_str(),
            shown["lanes"].as_array().map(Vec::len)
        ),
        (Some("Alle Karten"), Some(1))
    );
    app.get(format!("/board/spaces/{}", org.space.id))
        .acting_as(&org.lead)
        .await
        .assert_inertia()
        .component("board/Show")
        .equals("board.columns.1.wip", "0 von 3")
        .equals("board.may_move", true)
        .equals("board.may_manage", true);
    // Who does not see the space sees no board, on page and doors alike.
    let (status, _) = both(&app, &org.stranger, "board.show", &json!({ "space_id": org.space.id })).await;
    assert_eq!(status, 404);
    app.get(format!("/board/spaces/{}", org.space.id))
        .acting_as(&org.stranger)
        .await
        .assert_not_found();
    Ok(())
}

#[laravel::test]
async fn a_card_moves_through_the_sub_columns_and_closes_its_issue_when_done_req_brd_05_4_fa17(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let (progress, done) = (column_id(&shown, "In Arbeit"), column_id(&shown, "Erledigt"));
    let (status, moved) = move_card(&app, &org.lead, &org.open, progress, "doing").await;
    assert_eq!(status, 200, "{moved}");
    let mcp = doors::tool(
        &app,
        &org.lead,
        command("board.cards.move"),
        &json!({ "item_id": org.open.id, "column_id": progress, "part": "done" }),
    )
    .await;
    assert_eq!(mcp.0, 200, "{}", mcp.1);
    assert_eq!(
        layout(&board(&app, &org.lead, &org.space).await)[1].1,
        vec![vec![], vec![org.open.id]]
    );
    assert_eq!(
        OutboxEntry::query().count().await?,
        0,
        "no GitLab change inside open columns"
    );
    // Into the done column: GitLab closes the issue; meanwhile the card stays there.
    let (status, moved) = move_card(&app, &org.lead, &org.open, done, "doing").await;
    assert_eq!(status, 200, "{moved}");
    assert_eq!(
        (moved["state"].as_str(), moved["sync_state"].as_str()),
        (Some("closed"), Some("pending"))
    );
    let entry = OutboxEntry::query().first().await?.expect("outbox entry");
    assert_eq!(entry.kind, "gitlab.issue.update");
    let payload: Value = serde_json::from_str(&entry.payload).expect("payload");
    assert_eq!(payload["change"]["state"], "closed");
    assert!(layout(&board(&app, &org.lead, &org.space).await)[2].1[0].contains(&org.open.id));
    // Out of it again: reopened.
    let (status, moved) = move_card(&app, &org.lead, &org.closed, progress, "doing").await;
    assert_eq!((status, moved["state"].as_str()), (200, Some("opened")));
    // The history names the columns, so the flow counts the time in them.
    let columns: Vec<String> = ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_prefix.eq("WI") & ArtifactEvent::artifact_number.eq(org.open.id))
        .filter(ArtifactEvent::action.eq("moved"))
        .order_by(ArtifactEvent::id)
        .get()
        .await?
        .into_iter()
        .filter_map(|event| {
            event
                .after
                .and_then(|after| after.0["column"].as_str().map(str::to_owned))
        })
        .collect();
    assert_eq!(columns, ["In Arbeit", "In Arbeit (fertig)", "Erledigt"]);
    // A move to where the card stands records nothing new.
    move_card(&app, &org.lead, &org.second, column_id(&shown, "Bereit"), "doing").await;
    let second = ArtifactEvent::query()
        .filter(ArtifactEvent::artifact_number.eq(org.second.id) & ArtifactEvent::action.eq("moved"))
        .count()
        .await?;
    assert_eq!(second, 0);
    Ok(())
}

#[laravel::test]
async fn moving_needs_the_write_right_a_known_column_and_gitlab_for_a_state_change_req_brd_05_4_fa17(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let (ready, done) = (column_id(&shown, "Bereit"), column_id(&shown, "Erledigt"));
    let input = json!({ "item_id": org.open.id, "column_id": done });
    let (status, _) = both(&app, &org.member, "board.cards.move", &input).await;
    assert_eq!(status, 403);
    let (status, _) = both(&app, &org.stranger, "board.cards.move", &input).await;
    assert_eq!(status, 404);
    let (status, answer) = both(
        &app,
        &org.lead,
        "board.cards.move",
        &json!({ "item_id": org.open.id, "column_id": 999_999 }),
    )
    .await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (422, Some("Diese Spalte gibt es auf dem Board nicht."))
    );
    let (status, answer) = both(
        &app,
        &org.lead,
        "board.cards.move",
        &json!({ "item_id": org.open.id, "column_id": ready, "part": "done" }),
    )
    .await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (422, Some("Die Spalte „Bereit“ hat keine Unterspalten."))
    );
    // A column of another space's board is no column of this one.
    let other_space = create!(Space {
        team_id: unit(Some(&org.team), &kind("team", false).await?, "Andere").await?.id,
        name: "Anders",
        class: "V2"
    })
    .await?;
    let other_board = create!(Board {
        space_id: other_space.id,
        version: 1_i64,
        definition: None,
        definition_version: 0
    })
    .await?;
    let foreign = create!(BoardColumn {
        board_id: other_board.id,
        position: 0,
        name: "Fremd",
        wip_limit: None,
        split: false,
        done: false,
        value_key: None
    })
    .await?;
    let (status, _) = move_card(&app, &org.lead, &org.open, foreign.id, "doing").await;
    assert_eq!(status, 422);
    // Not in GitLab yet: it may move between open columns, not to done.
    let fresh = item(&org.team, "Neu", "opened", false).await?;
    let (status, _) = move_card(&app, &org.lead, &fresh, column_id(&shown, "In Arbeit"), "doing").await;
    assert_eq!(status, 200);
    let (status, answer) = move_card(&app, &org.lead, &fresh, done, "doing").await;
    assert_eq!(status, 409, "{answer}");
    Ok(())
}

#[laravel::test]
async fn the_wip_limit_stands_in_the_header_and_refuses_a_drop_over_it_req_brd_04_1_588e(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let ids: Vec<u64> = ["Bereit", "In Arbeit", "Erledigt"]
        .iter()
        .map(|name| column_id(&shown, name))
        .collect();
    let (status, updated) = both(
        &app,
        &org.lead,
        "board.columns.update",
        &json!({ "space_id": org.space.id, "columns": [
            { "id": ids[0], "name": "Bereit" },
            { "id": ids[1], "name": "In Arbeit", "wip_limit": 1, "split": true },
            { "id": ids[2], "name": "Erledigt", "done": true },
        ] }),
    )
    .await;
    assert_eq!(status, 200, "{updated}");
    assert_eq!(updated["columns"][1]["wip"], "0 von 1");
    let (status, _) = move_card(&app, &org.lead, &org.open, ids[1], "doing").await;
    assert_eq!(status, 200);
    // Moving within the column does not count the card twice.
    let (status, _) = move_card(&app, &org.lead, &org.open, ids[1], "done").await;
    assert_eq!(status, 200);
    let (status, answer) = both(
        &app,
        &org.lead,
        "board.cards.move",
        &json!({ "item_id": org.second.id, "column_id": ids[1] }),
    )
    .await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (409, Some("Die Spalte „In Arbeit“ ist voll: WIP-Grenze 1."))
    );
    let header = &board(&app, &org.lead, &org.space).await["columns"][1];
    assert_eq!(
        (header["wip"].as_str(), header["over"].as_bool()),
        (Some("1 von 1"), Some(false))
    );
    // Over the limit through GitLab or a lowered limit: the header shows it.
    both(
        &app,
        &org.lead,
        "board.columns.update",
        &json!({ "space_id": org.space.id, "columns": [
            { "id": ids[0], "name": "Bereit", "wip_limit": 1 },
            { "id": ids[1], "name": "In Arbeit", "wip_limit": 1, "split": true },
            { "id": ids[2], "name": "Erledigt", "done": true },
        ] }),
    )
    .await;
    let header = &board(&app, &org.lead, &org.space).await["columns"][0];
    assert_eq!(
        (header["wip"].as_str(), header["over"].as_bool()),
        (Some("1 von 1"), Some(false))
    );
    let third = item(&org.team, "Dritte", "opened", true).await?;
    let header = &board(&app, &org.lead, &org.space).await["columns"][0];
    assert_eq!(
        (header["wip"].as_str(), header["over"].as_bool()),
        (Some("2 von 1"), Some(true))
    );
    assert!(third.id > 0);
    Ok(())
}

#[laravel::test]
async fn managers_set_up_columns_and_cards_of_kept_columns_stay(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let ids: Vec<u64> = ["Bereit", "In Arbeit", "Erledigt"]
        .iter()
        .map(|name| column_id(&shown, name))
        .collect();
    move_card(&app, &org.lead, &org.open, ids[1], "done").await;
    let columns = json!([
        { "name": "Eingang" },
        { "id": ids[1], "name": "Umsetzung", "wip_limit": 4, "split": true },
        { "name": "Review", "split": true },
        { "id": ids[2], "name": "Fertig", "done": true },
    ]);
    let input = json!({ "space_id": org.space.id, "columns": columns });
    let (status, _) = both(&app, &org.member, "board.columns.update", &input).await;
    assert_eq!(status, 403);
    let (status, _) = both(&app, &org.stranger, "board.columns.update", &input).await;
    assert_eq!(status, 404);
    let (status, updated) = doors::rest(&app, &org.lead, command("board.columns.update"), &input).await;
    assert_eq!(status, 200, "{updated}");
    assert_eq!(
        layout(&updated),
        [
            ("Eingang".to_owned(), vec![vec![org.second.id]]),
            ("Umsetzung".to_owned(), vec![vec![], vec![org.open.id]]),
            ("Review".to_owned(), vec![vec![], vec![]]),
            ("Fertig".to_owned(), vec![vec![org.closed.id]]),
        ]
    );
    // Removing a column puts its cards where their state says.
    let (status, updated) = doors::tool(
        &app,
        &org.lead,
        command("board.columns.update"),
        &json!({ "space_id": org.space.id, "columns": [{ "name": "Offen" }, { "id": ids[2], "name": "Fertig", "done": true }] }),
    )
    .await;
    assert_eq!(status, 200, "{updated}");
    assert_eq!(layout(&updated)[0].1, vec![vec![org.second.id, org.open.id]]);
    // Refused definitions change nothing.
    for (columns, message) in [
        (
            json!([{ "name": "A" }, { "name": " a", "done": true }]),
            "Die Spalte „a“ gibt es zweimal.",
        ),
        (
            json!([{ "name": "A" }]),
            "Das Board braucht eine Spalte für erledigte Arbeit.",
        ),
    ] {
        let (status, answer) = both(
            &app,
            &org.lead,
            "board.columns.update",
            &json!({ "space_id": org.space.id, "columns": columns }),
        )
        .await;
        assert_eq!((status, answer["message"].as_str()), (422, Some(message)));
    }
    for columns in [
        json!([{ "id": 999_999, "name": "A" }, { "name": "B", "done": true }]),
        json!([{ "id": ids[2], "name": "A" }, { "id": ids[2], "name": "B", "done": true }]),
    ] {
        let (status, _) = both(
            &app,
            &org.lead,
            "board.columns.update",
            &json!({ "space_id": org.space.id, "columns": columns }),
        )
        .await;
        assert_eq!(status, 422);
    }
    assert_eq!(layout(&board(&app, &org.lead, &org.space).await).len(), 2);
    Ok(())
}

fn lane_id(board: &Value, name: &str) -> u64 {
    board["lanes"]
        .as_array()
        .expect("lanes")
        .iter()
        .find(|lane| lane["name"] == name)
        .and_then(|lane| lane["id"].as_u64())
        .unwrap_or_else(|| panic!("lane {name}"))
}

async fn place(app: &Application, user: &User, item: &WorkItem, column: u64, lane: u64) -> (u16, Value) {
    doors::rest(
        app,
        user,
        command("board.cards.move"),
        &json!({ "item_id": item.id, "column_id": column, "lane_id": lane }),
    )
    .await
}

#[laravel::test]
async fn managers_add_lanes_and_merge_cells_in_both_directions_req_brd_01_1_af69(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let all = lane_id(&shown, "Alle Karten");
    let lanes = json!({ "space_id": org.space.id, "lanes": [
        { "id": all, "name": "Geplant" },
        { "name": "Dringend" },
    ] });
    for (user, expected) in [(&org.member, 403), (&org.stranger, 404)] {
        let (status, _) = both(&app, user, "board.lanes.update", &lanes).await;
        assert_eq!(status, expected);
    }
    let (status, shown) = doors::rest(&app, &org.lead, command("board.lanes.update"), &lanes).await;
    assert_eq!(status, 200, "{shown}");
    let urgent = lane_id(&shown, "Dringend");
    assert_eq!(lane_id(&shown, "Geplant"), all, "a kept lane keeps its id");
    let ids: Vec<u64> = ["Bereit", "In Arbeit", "Erledigt"]
        .iter()
        .map(|name| column_id(&shown, name))
        .collect();
    // Horizontal: a queue over "Bereit" and "In Arbeit" in the urgent lane;
    // vertical: "Erledigt" over both lanes.
    let cells = json!({ "space_id": org.space.id, "cells": [
        { "name": "Queue", "lane_from_id": urgent, "lane_to_id": urgent,
          "column_from_id": ids[1], "column_to_id": ids[0], "wip_limit": 1 },
        { "lane_from_id": urgent, "lane_to_id": all, "column_from_id": ids[2], "column_to_id": ids[2] },
    ] });
    for (user, expected) in [(&org.member, 403), (&org.stranger, 404)] {
        let (status, _) = both(&app, user, "board.cells.update", &cells).await;
        assert_eq!(status, expected);
    }
    let (status, shown) = doors::tool(&app, &org.lead, command("board.cells.update"), &cells).await;
    assert_eq!(status, 200, "{shown}");
    let queue = &shown["cells"][0];
    assert_eq!(
        (&queue["name"], &queue["lanes"], &queue["columns"], &queue["wip"]),
        (&json!("Queue"), &json!([1, 1]), &json!([0, 1]), &json!("0 von 1"))
    );
    assert_eq!(
        (&shown["cells"][1]["lanes"], &shown["cells"][1]["columns"]),
        (&json!([0, 1]), &json!([2, 2]))
    );
    // The fields under a merged cell point at it; the closed card stands in the vertical one.
    let fields = |lane: usize| -> Vec<Value> {
        shown["lanes"][lane]["fields"]
            .as_array()
            .expect("fields")
            .iter()
            .map(|field| field["cell"].clone())
            .collect()
    };
    assert_eq!(fields(0), [Value::Null, Value::Null, json!(1)]);
    assert_eq!(fields(1), [json!(0), json!(0), json!(1)]);
    assert_eq!(card_ids(&shown["cells"][1]["parts"]), vec![vec![org.closed.id]]);
    // Refused cell definitions change nothing.
    for (cells, message) in [
        (
            json!([
                { "lane_from_id": all, "lane_to_id": urgent, "column_from_id": ids[0], "column_to_id": ids[1] },
                { "lane_from_id": urgent, "lane_to_id": urgent, "column_from_id": ids[1], "column_to_id": ids[1] },
            ]),
            "Eine verbundene Zelle umfasst mindestens zwei Felder.",
        ),
        (
            json!([{ "lane_from_id": all, "lane_to_id": all, "column_from_id": ids[1], "column_to_id": ids[2] }]),
            "Eine verbundene Zelle verbindet keine offenen mit erledigten Spalten.",
        ),
        (
            json!([{ "lane_from_id": 999_999, "lane_to_id": all, "column_from_id": ids[0], "column_to_id": ids[1] }]),
            "Diese Zeile oder Spalte gibt es auf dem Board nicht.",
        ),
    ] {
        let (status, answer) = both(
            &app,
            &org.lead,
            "board.cells.update",
            &json!({ "space_id": org.space.id, "cells": cells }),
        )
        .await;
        assert_eq!((status, answer["message"].as_str()), (422, Some(message)), "{answer}");
    }
    assert_eq!(
        board(&app, &org.lead, &org.space).await["cells"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    // A column change that makes a cell mix open and done drops that cell only.
    let (status, shown) = doors::rest(
        &app,
        &org.lead,
        command("board.columns.update"),
        &json!({ "space_id": org.space.id, "columns": [
            { "id": ids[0], "name": "Bereit", "done": true },
            { "id": ids[1], "name": "In Arbeit" },
            { "id": ids[2], "name": "Erledigt", "done": true },
        ] }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(app::bundles::board::BoardCell::query().count().await?, 1);
    let (status, shown) = doors::rest(
        &app,
        &org.lead,
        command("board.columns.update"),
        &json!({ "space_id": org.space.id, "columns": [
            { "id": ids[0], "name": "Bereit" },
            { "id": ids[1], "name": "In Arbeit", "split": true },
            { "id": ids[2], "name": "Erledigt", "done": true },
        ] }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    let (status, shown) = doors::tool(&app, &org.lead, command("board.cells.update"), &cells).await;
    assert_eq!(status, 200, "{shown}");
    // A lane change that keeps every cell inside keeps them all.
    let (status, shown) = both(
        &app,
        &org.lead,
        "board.lanes.update",
        &json!({ "space_id": org.space.id, "lanes": [
            { "id": all, "name": "Geplant" },
            { "id": urgent, "name": "Dringend" },
            { "name": "Später" },
        ] }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["cells"].as_array().map(Vec::len), Some(2), "{shown}");
    assert_eq!(app::bundles::board::BoardCell::query().count().await?, 2);
    // Removing the urgent lane removes the cells that no longer fit.
    let (status, shown) = both(
        &app,
        &org.lead,
        "board.lanes.update",
        &json!({ "space_id": org.space.id, "lanes": [{ "id": all, "name": "Geplant" }] }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(shown["cells"], json!([]));
    assert_eq!(app::bundles::board::BoardCell::query().count().await?, 0);
    let (status, answer) = both(
        &app,
        &org.lead,
        "board.lanes.update",
        &json!({ "space_id": org.space.id, "lanes": [{ "name": "A" }, { "name": " a" }] }),
    )
    .await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (422, Some("Die Zeile „a“ gibt es zweimal."))
    );
    // One stored lane named twice, under two names, is refused too.
    let (status, answer) = both(
        &app,
        &org.lead,
        "board.lanes.update",
        &json!({ "space_id": org.space.id, "lanes": [{ "id": all, "name": "A" }, { "id": all, "name": "B" }] }),
    )
    .await;
    assert_eq!(status, 422, "{answer}");
    Ok(())
}

#[laravel::test]
async fn cards_in_a_merged_cell_stand_together_under_its_own_limit_req_brd_01_2_4f19(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let all = lane_id(&shown, "Alle Karten");
    let (_, shown) = doors::rest(
        &app,
        &org.lead,
        command("board.lanes.update"),
        &json!({ "space_id": org.space.id, "lanes": [{ "id": all, "name": "Geplant" }, { "name": "Dringend" }] }),
    )
    .await;
    let urgent = lane_id(&shown, "Dringend");
    let (ready, progress) = (column_id(&shown, "Bereit"), column_id(&shown, "In Arbeit"));
    let (status, _) = both(
        &app,
        &org.lead,
        "board.cells.update",
        &json!({ "space_id": org.space.id, "cells": [{ "name": "Queue", "lane_from_id": urgent,
            "lane_to_id": urgent, "column_from_id": ready, "column_to_id": progress, "wip_limit": 1 }] }),
    )
    .await;
    assert_eq!(status, 200);
    // Dropped on any field of the cell, the card stands at its first column.
    let (status, moved) = place(&app, &org.lead, &org.open, progress, urgent).await;
    assert_eq!(status, 200, "{moved}");
    assert_eq!(
        (moved["column_id"].as_u64(), moved["lane_id"].as_u64()),
        (Some(ready), Some(urgent))
    );
    let shown = board(&app, &org.lead, &org.space).await;
    assert_eq!(card_ids(&shown["cells"][0]["parts"]), vec![vec![org.open.id]]);
    assert_eq!(
        (shown["cells"][0]["wip"].as_str(), shown["lanes"][1]["count"].as_u64()),
        (Some("1 von 1"), Some(1))
    );
    // The cell is full; the column beside it in the other lane is not.
    let (status, answer) = both(
        &app,
        &org.lead,
        "board.cards.move",
        &json!({ "item_id": org.second.id, "column_id": ready, "lane_id": urgent }),
    )
    .await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (409, Some("Die verbundene Zelle „Queue“ ist voll: WIP-Grenze 1."))
    );
    let (status, _) = place(&app, &org.lead, &org.second, progress, all).await;
    assert_eq!(status, 200);
    // Without a lane the card keeps its lane; a lane of another board is refused.
    let (status, moved) = move_card(&app, &org.lead, &org.open, ready, "doing").await;
    assert_eq!((status, moved["lane_id"].as_u64()), (200, Some(urgent)));
    let (status, answer) = place(&app, &org.lead, &org.open, ready, 999_999).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (422, Some("Diese Zeile gibt es auf dem Board nicht."))
    );
    Ok(())
}

fn queue_ids(board: &Value, lane: usize) -> Vec<u64> {
    card_ids(&board["lanes"][lane]["fields"][0]["parts"])
        .into_iter()
        .flatten()
        .collect()
}

#[laravel::test]
async fn a_lane_marked_as_queue_puts_ranked_cards_first_req_brd_02_1_e4ac(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let third = item(&org.team, "Dritte", "opened", true).await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let all = lane_id(&shown, "Alle Karten");
    let lanes = |queue: bool| {
        json!({ "space_id": org.space.id, "lanes": [
            { "id": all, "name": "Geplant" },
            { "name": "Prioritäten", "queue": queue },
        ] })
    };
    let (status, shown) = doors::rest(&app, &org.lead, command("board.lanes.update"), &lanes(false)).await;
    assert_eq!(status, 200, "{shown}");
    let lane = lane_id(&shown, "Prioritäten");
    let ready = column_id(&shown, "Bereit");
    // Cards that stood in the lane before it became a queue have no rank.
    for card in [&org.open, &org.second] {
        let (status, moved) = place(&app, &org.lead, card, ready, lane).await;
        assert_eq!(status, 200, "{moved}");
    }
    let unranked = queue_ids(&board(&app, &org.lead, &org.space).await, 1);
    let mut marked = lanes(true);
    marked["lanes"][1]["id"] = json!(lane);
    let (status, shown) = both(&app, &org.lead, "board.lanes.update", &marked).await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(
        (&shown["lanes"][0]["queue"], &shown["lanes"][1]["queue"]),
        (&json!(false), &json!(true))
    );
    assert_eq!(queue_ids(&shown, 1), unranked, "unranked cards keep their order");
    // A ranked card stands before the unranked ones.
    let (status, moved) = doors::rest(
        &app,
        &org.lead,
        command("board.cards.move"),
        &json!({ "item_id": third.id, "column_id": ready, "lane_id": lane, "position": 0 }),
    )
    .await;
    assert_eq!(status, 200, "{moved}");
    let mut expected = vec![third.id];
    expected.extend(&unranked);
    assert_eq!(queue_ids(&board(&app, &org.lead, &org.space).await, 1), expected);
    Ok(())
}

#[laravel::test]
async fn a_queue_lane_orders_its_cards_by_rank_set_on_both_doors_req_brd_02_2_4cec(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let third = item(&org.team, "Dritte", "opened", true).await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let all = lane_id(&shown, "Alle Karten");
    let (status, shown) = doors::rest(
        &app,
        &org.lead,
        command("board.lanes.update"),
        &json!({ "space_id": org.space.id, "lanes": [
            { "id": all, "name": "Geplant" },
            { "name": "Prioritäten", "queue": true },
        ] }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(
        (&shown["lanes"][0]["queue"], &shown["lanes"][1]["queue"]),
        (&json!(false), &json!(true))
    );
    let queue = lane_id(&shown, "Prioritäten");
    let ready = column_id(&shown, "Bereit");
    let rank = |item: &WorkItem, position: Option<u64>| {
        let mut input = json!({ "item_id": item.id, "column_id": ready, "lane_id": queue });
        if let Some(position) = position {
            input["position"] = json!(position);
        }
        input
    };
    // Without a position a card joins at the end; with one it goes there.
    for (card, position) in [(&org.open, None), (&org.second, Some(0)), (&third, Some(1))] {
        let (status, moved) = doors::rest(&app, &org.lead, command("board.cards.move"), &rank(card, position)).await;
        assert_eq!(status, 200, "{moved}");
    }
    let shown = board(&app, &org.lead, &org.space).await;
    assert_eq!(queue_ids(&shown, 1), [org.second.id, third.id, org.open.id]);
    // A rank change alone, the same on REST and MCP.
    let (status, _) = both(&app, &org.lead, "board.cards.move", &rank(&org.open, Some(0))).await;
    assert_eq!(status, 200);
    assert_eq!(
        queue_ids(&board(&app, &org.lead, &org.space).await, 1),
        [org.open.id, org.second.id, third.id]
    );
    let (status, _) = both(&app, &org.member, "board.cards.move", &rank(&third, Some(0))).await;
    assert_eq!(status, 403);
    // A position past the end means last.
    let (status, answer) = both(&app, &org.lead, "board.cards.move", &rank(&org.open, Some(501))).await;
    assert_eq!(status, 422, "the schema bounds a position: {answer}");
    let (status, answer) = both(&app, &org.lead, "board.cards.move", &rank(&org.open, Some(500))).await;
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        queue_ids(&board(&app, &org.lead, &org.space).await, 1),
        [org.second.id, third.id, org.open.id]
    );
    // Out of the queue the rank is gone; the rest keeps its order.
    let (status, _) = place(&app, &org.lead, &org.second, ready, all).await;
    assert_eq!(status, 200);
    let stored =
        app::bundles::board::BoardCard::first_where(app::bundles::board::BoardCard::work_item_id.eq(org.second.id))
            .await?
            .expect("card");
    assert_eq!((stored.rank, stored.lane_id), (None, Some(all)));
    let shown = board(&app, &org.lead, &org.space).await;
    assert_eq!(queue_ids(&shown, 1), [third.id, org.open.id]);
    // A plain lane keeps newest first.
    assert_eq!(queue_ids(&shown, 0), [org.second.id]);
    Ok(())
}

#[laravel::test]
async fn a_card_ranked_without_a_row_keeps_its_own_state(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    // The newest item of the team is closed, so a state taken from the wrong item would show.
    item(&org.team, "Zuletzt geschlossen", "closed", true).await?;
    let shown = board(&app, &org.lead, &org.space).await;
    let all = lane_id(&shown, "Alle Karten");
    let (status, shown) = doors::rest(
        &app,
        &org.lead,
        command("board.lanes.update"),
        &json!({ "space_id": org.space.id, "lanes": [{ "id": all, "name": "Alle Karten", "queue": true }] }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    let all = lane_id(&shown, "Alle Karten");
    let ready = column_id(&shown, "Bereit");
    // The open card stands in "Bereit" without a row; a card ranked before it gives it one.
    let (status, moved) = doors::rest(
        &app,
        &org.lead,
        command("board.cards.move"),
        &json!({ "item_id": org.second.id, "column_id": ready, "lane_id": all, "position": 0 }),
    )
    .await;
    assert_eq!(status, 200, "{moved}");
    let stored =
        app::bundles::board::BoardCard::first_where(app::bundles::board::BoardCard::work_item_id.eq(org.open.id))
            .await?
            .expect("the ranked card has a row");
    assert_eq!((stored.state.as_str(), stored.rank), ("opened", Some(2)));
    Ok(())
}

fn column_names(board: &Value) -> Vec<(String, bool)> {
    board["columns"]
        .as_array()
        .expect("columns")
        .iter()
        .map(|column| {
            (
                column["name"].as_str().unwrap_or_default().to_owned(),
                column["selected"].as_bool().unwrap_or_default(),
            )
        })
        .collect()
}

async fn define(app: &Application, user: &User, space: &Space, definition: Value) -> (u16, Value) {
    let mut input = definition;
    input["space_id"] = json!(space.id);
    doors::rest(app, user, command("board.definition.update"), &input).await
}

async fn block(from: &WorkItem, to: &WorkItem) -> laravel::Result<()> {
    create!(app::bundles::work_items::WorkItemLink {
        from_item_id: from.id,
        to_item_id: to.id,
        kind: "blocks"
    })
    .await?;
    Ok(())
}

async fn measure(title: &str, items: &[&WorkItem]) -> laravel::Result<()> {
    let made = create!(app::bundles::work_items::Measure { title: title }).await?;
    for item in items {
        create!(app::bundles::work_items::MeasurePart {
            measure_id: made.id,
            work_item_id: item.id,
            org_unit_id: item.org_unit_id,
            forecast_on: None
        })
        .await?;
    }
    Ok(())
}

#[laravel::test]
async fn a_board_takes_its_columns_from_fields_in_versions_req_brf_01_1_d8f8(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let (status, shown) = both(
        &app,
        &org.member,
        "board.definition.show",
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!((status, shown["version"].as_i64()), (200, Some(0)));
    let blockers = shown["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .find(|field| field["key"] == "work_items.blockers")
        .cloned()
        .expect("the work items register their blockers");
    assert_eq!(blockers["multi"], json!(true));
    let state = json!({ "axis": { "fields": ["work_items.state"] } });
    for (user, expected) in [(&org.member, 403), (&org.stranger, 404)] {
        let mut input = state.clone();
        input["space_id"] = json!(org.space.id);
        let (status, _) = both(&app, user, "board.definition.update", &input).await;
        assert_eq!(status, expected);
    }
    let (status, shown) = define(&app, &org.lead, &org.space, state).await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(
        layout(&shown),
        [
            ("Offen".to_owned(), vec![vec![org.second.id, org.open.id]]),
            ("Erledigt".to_owned(), vec![vec![org.closed.id]]),
            ("Ohne Wert".to_owned(), vec![vec![]]),
        ]
    );
    assert_eq!(
        (shown["definition_version"].as_i64(), &shown["axis"]),
        (Some(1), &json!(["Status"]))
    );
    assert_eq!(shown["columns"][0]["derived"], json!(true));
    // A tuple shows only the tuples that occur; set through MCP this time.
    let (status, shown) = doors::tool(
        &app,
        &org.lead,
        command("board.definition.update"),
        &json!({ "space_id": org.space.id, "axis": { "fields": ["work_items.state", "work_items.blocked"] } }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(
        column_names(&shown),
        [
            ("Offen · Nicht blockiert".to_owned(), true),
            ("Erledigt · Nicht blockiert".to_owned(), true)
        ]
    );
    // Several values: a card stands in each of their columns.
    block(&org.second, &org.open).await?;
    block(&org.closed, &org.open).await?;
    let (_, shown) = define(
        &app,
        &org.lead,
        &org.space,
        json!({ "axis": { "fields": ["work_items.blockers"] } }),
    )
    .await;
    let (by_second, by_closed) = (
        format!("WI-{} Normdaten", org.second.id),
        format!("WI-{} Altlast", org.closed.id),
    );
    let mut expected = vec![
        (by_second.clone(), vec![vec![org.open.id]]),
        (by_closed.clone(), vec![vec![org.open.id]]),
    ];
    expected.sort_by_key(|(name, _)| name.clone());
    expected.push(("Ohne Wert".to_owned(), vec![vec![org.second.id, org.closed.id]]));
    let mut got = layout(&shown);
    got[..2].sort_by_key(|(name, _)| name.clone());
    assert_eq!(got, expected);
    assert_eq!(
        shown["lanes"][0]["fields"][0]["parts"][0]["cards"][0]["copies"],
        json!(2)
    );
    // A new value adds its column at once, without editing the board.
    measure("Umzug", &[&org.open]).await?;
    let (_, shown) = define(
        &app,
        &org.lead,
        &org.space,
        json!({ "axis": { "fields": ["work_items.measure"] } }),
    )
    .await;
    assert_eq!(
        column_names(&shown)
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["Umzug", "Ohne Wert"]
    );
    measure("Neu", &[&org.second]).await?;
    let names: Vec<String> = column_names(&board(&app, &org.lead, &org.space).await)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["Umzug", "Neu", "Ohne Wert"]);
    // On an axis cards keep their columns; the hand-made columns cannot be edited meanwhile.
    let shown = board(&app, &org.lead, &org.space).await;
    let (status, answer) = move_card(&app, &org.lead, &org.closed, column_id(&shown, "Umzug"), "doing").await;
    assert_eq!(status, 409, "{answer}");
    let (status, _) = move_card(&app, &org.lead, &org.open, column_id(&shown, "Umzug"), "doing").await;
    assert_eq!(status, 200, "a card may move to a column it stands in");
    assert_eq!(OutboxEntry::query().count().await?, 0, "no state change on an axis");
    let (status, _) = both(
        &app,
        &org.lead,
        "board.columns.update",
        &json!({ "space_id": org.space.id, "columns": [{ "name": "A" }, { "name": "B", "done": true }] }),
    )
    .await;
    assert_eq!(status, 422);
    // Without an axis the columns set up by hand come back, with their cards.
    let (_, shown) = define(&app, &org.lead, &org.space, json!({ "axis": null })).await;
    assert_eq!(
        column_names(&shown)
            .into_iter()
            .map(|(name, _)| name)
            .collect::<Vec<_>>(),
        ["Bereit", "In Arbeit", "Erledigt"]
    );
    let (_, shown) = both(
        &app,
        &org.lead,
        "board.definition.show",
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!(
        (shown["version"].as_i64(), shown["history"].as_array().map(Vec::len)),
        (Some(5), Some(5))
    );
    assert_eq!(shown["definition"], json!({ "axis": null, "filter": [] }));
    Ok(())
}

#[laravel::test]
async fn a_subset_marks_other_values_and_definitions_are_bounded_req_brf_03_1_d05a(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    let (status, shown) = define(
        &app,
        &org.lead,
        &org.space,
        json!({ "axis": { "fields": ["work_items.state"], "mode": "manual", "subset": [["closed"]] } }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    assert_eq!(
        column_names(&shown),
        [("Erledigt".to_owned(), true), ("Offen".to_owned(), false)],
        "a value outside the subset is marked, its cards never hidden"
    );
    assert_eq!(layout(&shown)[1].1, vec![vec![org.second.id, org.open.id]]);
    // A filter keeps cards out, also on hand-made columns.
    let (_, shown) = define(
        &app,
        &org.lead,
        &org.space,
        json!({ "filter": [{ "field": "work_items.state", "values": ["opened", null] }] }),
    )
    .await;
    let shown_ids: Vec<u64> = layout(&shown)
        .into_iter()
        .flat_map(|(_, parts)| parts.into_iter().flatten())
        .collect();
    assert_eq!(shown_ids, [org.second.id, org.open.id]);
    let eleven: Vec<Value> = (0..11)
        .map(|_| json!({ "field": "work_items.state", "values": ["opened"] }))
        .collect();
    for (definition, message) in [
        (
            json!({ "axis": { "fields": ["owner"] } }),
            "Das Feld „owner“ gibt es nicht.",
        ),
        (
            json!({ "axis": { "fields": [] } }),
            "Das Feld „axis.fields“ hat mindestens 1 Einträge.",
        ),
        (
            json!({ "axis": { "fields": ["work_items.state"], "mode": "manual", "subset": [["opened", "x"]] } }),
            "Die Auswahl der Spalten passt nicht zu den Feldern der Achse.",
        ),
        (
            json!({ "filter": eleven }),
            "Das Feld „filter“ hat höchstens 10 Einträge.",
        ),
    ] {
        let mut input = definition;
        input["space_id"] = json!(org.space.id);
        let (status, answer) = both(&app, &org.lead, "board.definition.update", &input).await;
        assert_eq!((status, answer["message"].as_str()), (422, Some(message)));
    }
    let (_, shown) = both(
        &app,
        &org.lead,
        "board.definition.show",
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!(
        shown["version"].as_i64(),
        Some(2),
        "a refused definition makes no version"
    );
    Ok(())
}

#[laravel::test]
async fn a_new_value_adds_its_column_and_several_values_copy_the_card_req_brf_04_1_f9f2(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    // Several values: a card stands in each of their columns, marked as a copy.
    block(&org.second, &org.open).await?;
    block(&org.closed, &org.open).await?;
    let (status, shown) = define(
        &app,
        &org.lead,
        &org.space,
        json!({ "axis": { "fields": ["work_items.blockers"] } }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    let mut got = layout(&shown);
    got[..2].sort_by_key(|(name, _)| name.clone());
    let mut expected = vec![
        (format!("WI-{} Normdaten", org.second.id), vec![vec![org.open.id]]),
        (format!("WI-{} Altlast", org.closed.id), vec![vec![org.open.id]]),
    ];
    expected.sort_by_key(|(name, _)| name.clone());
    expected.push(("Ohne Wert".to_owned(), vec![vec![org.second.id, org.closed.id]]));
    assert_eq!(got, expected);
    assert_eq!(
        shown["lanes"][0]["fields"][0]["parts"][0]["cards"][0]["copies"],
        json!(2)
    );
    // A new value adds its column at once, without editing the board.
    measure("Umzug", &[&org.open]).await?;
    define(
        &app,
        &org.lead,
        &org.space,
        json!({ "axis": { "fields": ["work_items.measure"] } }),
    )
    .await;
    measure("Neu", &[&org.second]).await?;
    let names: Vec<String> = column_names(&board(&app, &org.lead, &org.space).await)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["Umzug", "Neu", "Ohne Wert"]);
    let (_, shown) = both(
        &app,
        &org.lead,
        "board.definition.show",
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!(
        shown["version"].as_i64(),
        Some(2),
        "the new column needed no new version"
    );
    Ok(())
}

#[laravel::test]
async fn a_definition_over_100_columns_is_refused_with_the_reason_req_brf_04_2_6ee5(
    app: Application,
) -> laravel::Result<()> {
    let org = org().await?;
    // Over 100 columns: refused with the reason.
    for n in 0..100 {
        let blocker = item(&org.team, &format!("Blocker {n}"), "opened", true).await?;
        block(&blocker, &org.open).await?;
    }
    let (status, answer) = define(
        &app,
        &org.lead,
        &org.space,
        json!({ "axis": { "fields": ["work_items.blockers"] } }),
    )
    .await;
    assert_eq!(status, 422);
    assert_eq!(
        answer["message"].as_str(),
        Some("Das Board hätte 101 Spalten; erlaubt sind höchstens 100. Wählen Sie weniger Werte oder Felder.")
    );
    let (_, shown) = both(
        &app,
        &org.lead,
        "board.definition.show",
        &json!({ "space_id": org.space.id }),
    )
    .await;
    assert_eq!(
        shown["version"].as_i64(),
        Some(0),
        "a refused definition makes no version"
    );
    Ok(())
}

#[laravel::test]
async fn showing_a_field_board_again_writes_no_unchanged_column(app: Application) -> laravel::Result<()> {
    let org = org().await?;
    let (status, shown) = define(
        &app,
        &org.lead,
        &org.space,
        json!({ "axis": { "fields": ["work_items.state"] } }),
    )
    .await;
    assert_eq!(status, 200, "{shown}");
    board(&app, &org.lead, &org.space).await;
    laravel::db::query!("UPDATE board_columns SET updated_at = TIMESTAMP '2000-01-01' WHERE value_key IS NOT NULL")
        .statement()
        .await?;
    board(&app, &org.lead, &org.space).await;
    let written: Option<i64> = laravel::db::query!(
        "SELECT count(*) FROM board_columns WHERE value_key IS NOT NULL AND updated_at <> TIMESTAMP '2000-01-01'"
    )
    .scalar()
    .await?;
    let derived: Option<i64> = laravel::db::query!("SELECT count(*) FROM board_columns WHERE value_key IS NOT NULL")
        .scalar()
        .await?;
    assert!(derived.unwrap_or_default() > 1, "the field board has derived columns");
    assert_eq!(
        written,
        Some(0),
        "a column already named and placed is not written again"
    );
    Ok(())
}
