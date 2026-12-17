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

/// Column name, then the card ids of each part.
fn layout(board: &Value) -> Vec<(String, Vec<Vec<u64>>)> {
    board["columns"]
        .as_array()
        .expect("columns")
        .iter()
        .map(|column| {
            let parts = column["parts"]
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

// req: BRD-05.3, BRD-03.1
#[laravel::test]
async fn each_space_has_one_board_with_ready_in_progress_and_done(app: Application) -> laravel::Result<()> {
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
    let cards = &shown["columns"][0]["parts"][0]["cards"];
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

// req: BRD-03.1, BRD-05.4
#[laravel::test]
async fn a_card_moves_through_the_sub_columns_and_closes_its_issue_when_done(app: Application) -> laravel::Result<()> {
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

// req: BRD-05.4
#[laravel::test]
async fn moving_needs_the_write_right_a_known_column_and_gitlab_for_a_state_change(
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
        version: 1_i64
    })
    .await?;
    let foreign = create!(BoardColumn {
        board_id: other_board.id,
        position: 0,
        name: "Fremd",
        wip_limit: None,
        split: false,
        done: false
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

// req: BRD-04.1, BRD-04.2
#[laravel::test]
async fn the_wip_limit_stands_in_the_header_and_refuses_a_drop_over_it(app: Application) -> laravel::Result<()> {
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

// req: BRD-05.3, BRD-03.1
#[laravel::test]
async fn a_card_shows_where_gitlab_puts_it_and_counts_only_its_own_checklist(app: Application) -> laravel::Result<()> {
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
    assert_eq!(shown["columns"][1]["parts"][1]["cards"][0]["checklist"], json!([1, 1]));
    Ok(())
}
