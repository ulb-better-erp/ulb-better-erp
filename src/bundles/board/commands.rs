//! The bundle's commands over REST and MCP: read a space's board, set up
//! its columns, move a card. The page reads with the same functions
//! (`view.rs`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_board::cells::{self, Cell, CellError, Lane, cell_at};
use ulb_bundle_board::queue::{self, Ranked};
use ulb_bundle_board::{self as rules, BoardError, Column, Part};
use ulb_bundle_gitlab_sync::items::{Change, State};
use ulb_core::events::{Actor, NewEvent, PLATFORM};

use super::KEY;
use super::definition::definition_of;
use super::view::{self, Layout, columns_of, ensure, layout_of, lock, placements, prune_cells, rule_column};
use crate::bundles::gitlab_sync::items::{append, queue_change, ref_id, visible_item};
use crate::bundles::work_items::{item_space, visible_space};
use crate::models::User;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};
use crate::spaces::{SPACES_MANAGE, Space, require_visible};

fn refused(error: &BoardError) -> laravel::Error {
    laravel::abort_with(error.status(), error.to_string())
}

fn cell_refused(error: &CellError) -> laravel::Error {
    laravel::abort_with(422, error.to_string())
}

pub(super) fn space_schema(extra: Value, required: &[&str]) -> Value {
    let mut properties = json!({ "space_id": { "type": "integer", "minimum": 1 } });
    if let (Some(target), Some(extra)) = (properties.as_object_mut(), extra.as_object()) {
        target.extend(extra.clone());
    }
    let mut needed = vec!["space_id"];
    needed.extend_from_slice(required);
    json!({ "type": "object", "properties": properties, "required": needed, "additionalProperties": false })
}

fn columns_schema() -> Value {
    space_schema(
        json!({
            "columns": {
                "type": "array",
                "minItems": 1,
                "maxItems": rules::MAX_COLUMNS,
                "description": "The columns in board order; give `id` to keep a column and its cards.",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer", "minimum": 1 },
                        "name": { "type": "string", "minLength": 1, "maxLength": rules::MAX_NAME_CHARS },
                        "wip_limit": { "type": ["integer", "null"], "minimum": 1, "maximum": rules::MAX_WIP },
                        "split": { "type": "boolean", "description": "Sub-columns \"in Arbeit\" and \"fertig\"" },
                        "done": { "type": "boolean", "description": "A card here is done: its GitLab issue is closed" },
                    },
                    "required": ["name"],
                    "additionalProperties": false,
                },
            },
        }),
        &["columns"],
    )
}

fn lanes_schema() -> Value {
    space_schema(
        json!({
            "lanes": {
                "type": "array",
                "minItems": 1,
                "maxItems": cells::MAX_LANES,
                "description": "The lanes (rows) in board order; give `id` to keep a lane and its cards.",
                "items": {
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer", "minimum": 1 },
                        "name": { "type": "string", "minLength": 1, "maxLength": rules::MAX_NAME_CHARS },
                        "queue": { "type": "boolean", "description": "A priority queue: its cards stand in rank order" },
                    },
                    "required": ["name"],
                    "additionalProperties": false,
                },
            },
        }),
        &["lanes"],
    )
}

fn cells_schema() -> Value {
    space_schema(
        json!({
            "cells": {
                "type": "array",
                "maxItems": cells::MAX_CELLS,
                "description": "All merged cells of the board; each spans lanes and columns from corner to corner.",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "maxLength": rules::MAX_NAME_CHARS },
                        "lane_from_id": { "type": "integer", "minimum": 1 },
                        "lane_to_id": { "type": "integer", "minimum": 1 },
                        "column_from_id": { "type": "integer", "minimum": 1 },
                        "column_to_id": { "type": "integer", "minimum": 1 },
                        "wip_limit": { "type": ["integer", "null"], "minimum": 1, "maximum": rules::MAX_WIP },
                    },
                    "required": ["lane_from_id", "lane_to_id", "column_from_id", "column_to_id"],
                    "additionalProperties": false,
                },
            },
        }),
        &["cells"],
    )
}

fn move_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "item_id": { "type": "integer", "minimum": 1 },
            "column_id": { "type": "integer", "minimum": 1 },
            "part": { "type": "string", "enum": ["doing", "done"], "description": "Sub-column, default doing" },
            "lane_id": {
                "type": "integer", "minimum": 1,
                "description": "Lane (row), default the card's lane; a merged cell takes the card at its first lane and column",
            },
            "position": {
                "type": "integer", "minimum": 0, "maximum": rules::CARDS,
                "description": "In a queue lane: the place among the target's cards, 0 first; default last",
            },
        },
        "required": ["item_id", "column_id"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "board.show", method: Method::Get, path: "/api/board/spaces/{space_id}", status: 200,
        description: "The Kanban board of a space: its columns in order with WIP limit, count and whether the \
            column is over its limit, the sub-columns \"in Arbeit\" and \"fertig\" of split columns, and the \
            cards (the work items of the space's team, newest 500) in them. 404 if the caller may not see the \
            space.",
        input_schema: || space_schema(json!({}), &[]), run: show,
    }
}
inventory::submit! { CommandSpace { command: "board.show", space: SpaceOf::Path } }
inventory::submit! {
    ShowsNoPersons { command: "board.show", reason: "columns and cards: titles, states, blocked marks (#26)" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "board.columns.update", method: Method::Put, path: "/api/board/spaces/{space_id}/columns",
        status: 200,
        description: "Sets up the columns of a space's board: name, WIP limit, sub-columns, done. 1 to 100 \
            columns, unique names, at least one open and one done column. A column given with its `id` keeps \
            its cards; a column left out is removed and its cards stand where their state puts them. Needs \
            spaces.manage on the space's team (403).",
        input_schema: columns_schema, run: update_columns,
    }
}
inventory::submit! { CommandSpace { command: "board.columns.update", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "board.lanes.update", method: Method::Put, path: "/api/board/spaces/{space_id}/lanes",
        status: 200,
        description: "Sets up the lanes (rows) of a space's board: 1 to 100 lanes, unique names, each maybe a \
            priority queue whose cards stand in rank order. A lane given with its `id` keeps its cards; the cards of a lane left out move to the first lane, and merged cells \
            that no longer fit are removed. Needs spaces.manage on the space's team (403).",
        input_schema: lanes_schema, run: update_lanes,
    }
}
inventory::submit! { CommandSpace { command: "board.lanes.update", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "board.cells.update", method: Method::Put, path: "/api/board/spaces/{space_id}/cells",
        status: 200,
        description: "Sets all merged cells of a space's board: each a rectangle of lanes and columns (at least \
            two fields, no overlap, not over open and done columns together) with a name and its own WIP limit. \
            Cards inside a merged cell stand in it together. Needs spaces.manage on the space's team (403).",
        input_schema: cells_schema, run: update_cells,
    }
}
inventory::submit! { CommandSpace { command: "board.cells.update", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "board.cards.move", method: Method::Post, path: "/api/board/cards/{item_id}/move",
        status: 200,
        description: "Moves a work item's card on its space's board to a lane, column and sub-column; in a \
            queue lane `position` sets its rank (0 first, default last) and the place is ranked anew. Into a done \
            column it closes the GitLab issue, out of one it reopens it (the work item is pending until GitLab \
            took it). 409 when the column is at its WIP limit or the work item is not in GitLab yet and the \
            move would change its state. Needs gitlab_sync.items.write on the work item's team (403).",
        input_schema: move_schema, run: move_card,
    }
}
inventory::submit! { CommandSpace { command: "board.cards.move", space: SpaceOf::Object(item_space) } }

fn show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = require_visible(call.user.id, call.id("space_id")?).await?;
        to_json(view::view(&call.user, &space).await?)
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnInput {
    id: Option<u64>,
    name: String,
    #[serde(default)]
    wip_limit: Option<u32>,
    #[serde(default)]
    split: bool,
    #[serde(default)]
    done: bool,
}

#[derive(Debug, Deserialize)]
struct ColumnsInput {
    columns: Vec<ColumnInput>,
}

pub(super) async fn require_manager(user: &User, space: &Space) -> laravel::Result<()> {
    let tree = crate::org::load_tree().await?;
    crate::roles::actor(user.id)
        .await?
        .require(&tree, SPACES_MANAGE, space.team_id)
        .map_err(|error| crate::roles::refused(&error))
}

fn update_columns(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = require_visible(call.user.id, call.id("space_id")?).await?;
        require_manager(&call.user, &space).await?;
        let input: ColumnsInput = call.input()?;
        let ids: Vec<Option<u64>> = input.columns.iter().map(|column| column.id).collect();
        let wanted = rules::check_columns(
            input
                .columns
                .into_iter()
                .map(|column| Column {
                    name: column.name,
                    wip_limit: column.wip_limit,
                    split: column.split,
                    done: column.done,
                })
                .collect(),
        )
        .map_err(|error| refused(&error))?;
        let board = ensure(&space).await?;
        laravel::db::transaction(async |_| {
            let board = lock(&board).await?;
            if definition_of(&board).axis.is_some() {
                return Err(laravel::abort_with(
                    422,
                    "Die Spalten dieses Boards kommen aus Feldern; ändern Sie dafür die Definition des Boards.",
                ));
            }
            let stored = columns_of(&board).await?;
            // An id must name a column of this board, once.
            let mut seen = Vec::new();
            for id in ids.iter().flatten() {
                laravel::abort_unless(stored.iter().any(|column| column.id == *id) && !seen.contains(id), 422)?;
                seen.push(*id);
            }
            view::store_columns(&board, &stored, &wanted, &ids).await?;
            prune_cells(&board, &Layout::load(&board, None).await?).await
        })
        .await?;
        to_json(view::view(&call.user, &space).await?)
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaneInput {
    id: Option<u64>,
    name: String,
    #[serde(default)]
    queue: bool,
}

#[derive(Debug, Deserialize)]
struct LanesInput {
    lanes: Vec<LaneInput>,
}

fn update_lanes(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = require_visible(call.user.id, call.id("space_id")?).await?;
        require_manager(&call.user, &space).await?;
        let input: LanesInput = call.input()?;
        let ids: Vec<Option<u64>> = input.lanes.iter().map(|lane| lane.id).collect();
        let wanted = cells::check_lanes(
            input
                .lanes
                .into_iter()
                .map(|lane| Lane {
                    name: lane.name,
                    queue: lane.queue,
                })
                .collect(),
        )
        .map_err(|error| cell_refused(&error))?;
        let board = ensure(&space).await?;
        laravel::db::transaction(async |_| {
            let board = lock(&board).await?;
            let stored = layout_of(&board, &space).await?.0.lanes;
            let mut seen = Vec::new();
            for id in ids.iter().flatten() {
                laravel::abort_unless(stored.iter().any(|lane| lane.id == *id) && !seen.contains(id), 422)?;
                seen.push(*id);
            }
            view::store_lanes(&board, &stored, &wanted, &ids).await?;
            prune_cells(&board, &layout_of(&board, &space).await?.0).await
        })
        .await?;
        to_json(view::view(&call.user, &space).await?)
    })
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CellInput {
    #[serde(default)]
    name: String,
    lane_from_id: u64,
    lane_to_id: u64,
    column_from_id: u64,
    column_to_id: u64,
    #[serde(default)]
    wip_limit: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct CellsInput {
    cells: Vec<CellInput>,
}

fn update_cells(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = require_visible(call.user.id, call.id("space_id")?).await?;
        require_manager(&call.user, &space).await?;
        let input: CellsInput = call.input()?;
        let board = ensure(&space).await?;
        laravel::db::transaction(async |_| {
            let board = lock(&board).await?;
            let (layout, _) = layout_of(&board, &space).await?;
            let unknown = || laravel::abort_with(422, "Diese Zeile oder Spalte gibt es auf dem Board nicht.");
            let lane = |id: u64| layout.lanes.iter().position(|lane| lane.id == id).ok_or_else(unknown);
            let column = |id: u64| {
                layout
                    .columns
                    .iter()
                    .position(|column| column.id == id)
                    .ok_or_else(unknown)
            };
            let mut wanted = Vec::with_capacity(input.cells.len());
            for cell in &input.cells {
                let (a, b) = (lane(cell.lane_from_id)?, lane(cell.lane_to_id)?);
                let (c, d) = (column(cell.column_from_id)?, column(cell.column_to_id)?);
                wanted.push(Cell {
                    name: cell.name.clone(),
                    lanes: (a.min(b), a.max(b)),
                    columns: (c.min(d), c.max(d)),
                    wip_limit: cell.wip_limit,
                });
            }
            let checked = cells::check_cells(wanted, layout.lanes.len(), &layout.rule_columns())
                .map_err(|error| cell_refused(&error))?;
            view::store_cells(&board, &layout, &checked).await
        })
        .await?;
        to_json(view::view(&call.user, &space).await?)
    })
}

#[derive(Debug, Deserialize)]
struct MoveInput {
    column_id: u64,
    part: Option<String>,
    lane_id: Option<u64>,
    position: Option<usize>,
}

fn move_card(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        laravel::abort_unless(
            crate::bundles::work_items::links::may_write(&call.user, &item).await?,
            403,
        )?;
        let space = visible_space(call.user.id, &item).await?.ok_or_else(|| {
            laravel::abort_with(409, "Das Team dieses Arbeitspakets hat keinen Raum, also kein Board.")
        })?;
        let input: MoveInput = call.input()?;
        let part = match input.part.as_deref() {
            None => Part::Doing,
            Some(key) => {
                Part::parse(key).ok_or_else(|| laravel::abort_with(422, "Diese Unterspalte gibt es nicht."))?
            }
        };
        let board = ensure(&space).await?;
        let user = call.user.id;
        let moved = laravel::db::transaction(async |_| {
            let board = lock(&board).await?;
            let (layout, shaped) = layout_of(&board, &space).await?;
            let column = layout
                .columns
                .iter()
                .position(|column| column.id == input.column_id)
                .ok_or_else(|| laravel::abort_with(422, "Diese Spalte gibt es auf dem Board nicht."))?;
            let placed = placements(&layout, &shaped).await?;
            let places = &placed.places;
            let items = &shaped.items;
            let before = places.get(&item.id).copied();
            let lane = match input.lane_id {
                Some(id) => layout
                    .lanes
                    .iter()
                    .position(|lane| lane.id == id)
                    .ok_or_else(|| laravel::abort_with(422, "Diese Zeile gibt es auf dem Board nicht."))?,
                None => before.map_or(0, |place| place.lane),
            };
            let rule_cells = layout.rule_cells();
            let cell = cell_at(&rule_cells, lane, column);
            // A card dropped anywhere into a merged cell stands at its anchor.
            let (lane, index) = cell.map_or((lane, column), |cell| rule_cells[cell].anchor());
            let columns = &layout.columns;
            let derived = columns[index].value_key.is_some();
            // On an axis the values place the card; a drop into another column would set them (#220).
            if derived && !placed.columns_of(item.id).contains(&index) {
                return Err(laravel::abort_with(
                    409,
                    "Die Spalten dieses Boards kommen aus Feldern. Karten bleiben in ihren Spalten; Zeile und \
                     Rang lassen sich ändern.",
                ));
            }
            let target = rule_column(&columns[index]);
            let others = placed.in_column(index, item.id);
            rules::check_drop(&target, part, others).map_err(|error| refused(&error))?;
            if let Some(cell) = cell {
                let anchor = rule_cells[cell].anchor();
                let inside = places
                    .iter()
                    .filter(|(id, place)| **id != item.id && (place.lane, place.column) == anchor)
                    .count();
                cells::check_cell_room(&rule_cells[cell], inside).map_err(|error| refused(&error))?;
            }
            let mut item = item;
            let mut state = item.state.clone();
            if let Some(next) = rules::state_after(&item.state, &target).filter(|_| !derived) {
                let next_state = if next == "closed" { State::Closed } else { State::Opened };
                let change = Change {
                    title: None,
                    state: Some(next_state),
                };
                item = queue_change(item, user, &change).await?;
                next.clone_into(&mut state);
            }
            let (item_id, column_id, lane_id, now) = (
                item.id.cast_signed(),
                columns[index].id.cast_signed(),
                layout.lanes.get(lane).map(|row| row.id.cast_signed()),
                laravel::now().timestamp(),
            );
            let part_key = part.key();
            laravel::db::query!(
                "INSERT INTO board_cards (work_item_id, column_id, lane_id, part, state, rank, created_at, updated_at)
                 VALUES ({item_id}, {column_id}, {lane_id}, {part_key}, {state}, NULL, {now}, {now})
                 ON CONFLICT (work_item_id) DO UPDATE SET column_id = EXCLUDED.column_id,
                     lane_id = EXCLUDED.lane_id, part = EXCLUDED.part, state = EXCLUDED.state,
                     rank = NULL, updated_at = EXCLUDED.updated_at"
            )
            .statement()
            .await?;
            // A queue lane: the whole place is ranked anew, the moved card at its position (BRD-02).
            if layout.lanes.get(lane).is_some_and(|row| row.queue) {
                let others: Vec<Ranked> = places
                    .iter()
                    .filter(|(id, place)| {
                        **id != item.id && (place.lane, place.column, place.part) == (lane, index, part)
                    })
                    .map(|(id, place)| Ranked {
                        id: *id,
                        rank: place.rank,
                    })
                    .collect();
                for (id, rank) in queue::rerank(others, item.id, input.position) {
                    // A card without a row gets one at the place it stands; a row keeps all but its rank.
                    // The moved card got its row above, so its state here is never written.
                    let card_state = items
                        .iter()
                        .find(|other| other.id == id)
                        .map_or(state.as_str(), |other| other.state.as_str());
                    let id = id.cast_signed();
                    laravel::db::query!(
                        "INSERT INTO board_cards (work_item_id, column_id, lane_id, part, state, rank, created_at,
                             updated_at)
                         VALUES ({id}, {column_id}, {lane_id}, {part_key}, {card_state}, {rank}, {now}, {now})
                         ON CONFLICT (work_item_id) DO UPDATE SET rank = EXCLUDED.rank, updated_at = EXCLUDED.updated_at"
                    )
                    .statement()
                    .await?;
                }
            }
            // The history keeps the column, so the flow counts the time in it (WI-07).
            let step = |at: Option<view::Place>| {
                at.and_then(|place| {
                    columns
                        .get(place.column)
                        .map(|column| rule_column(column).step_name(place.part))
                })
            };
            let from = step(before);
            let to = target.step_name(part);
            if from.as_deref() != Some(to.as_str()) {
                append(NewEvent {
                    artifact: ref_id(item.id)?,
                    actor: Actor::Account(user),
                    action: "moved".to_owned(),
                    source: PLATFORM.to_owned(),
                    occurred_at_ms: None,
                    external_id: None,
                    before: from.map(|column| json!({ "title": item.title, "state": item.state, "column": column })),
                    after: Some(json!({ "title": item.title, "state": state, "column": to })),
                    scope: None,
                })
                .await?;
            }
            Ok::<_, laravel::Error>(json!({
                "item_id": item.id,
                "column_id": columns[index].id,
                "lane_id": layout.lanes.get(lane).map(|row| row.id),
                "part": part.key(),
                "state": state,
                "sync_state": item.sync_state,
            }))
        })
        .await?;
        Ok(moved)
    })
}
