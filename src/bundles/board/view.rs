//! Reading a board: made on first use with the default columns, its
//! columns, where each card stands and the WIP state of each column. The
//! page and both doors read with these functions.

use std::collections::BTreeMap;

use laravel::db;
use serde::Serialize;
use ulb_bundle_board::cells::{Cell, DEFAULT_LANE, Lane, cell_at};
use ulb_bundle_board::queue::{Ranked, queue_order};
use ulb_bundle_board::{self as rules, Column, Part, Wip};

use super::definition::{Shaped, definition_of, shape, sync_columns};
use super::{Board, BoardCard, BoardCell, BoardColumn, BoardLane};
use crate::bundles::gitlab_sync::ITEMS_WRITE;
use crate::bundles::gitlab_sync::items::PREFIX;
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::bundles::work_items::ChecklistEntry;
use crate::models::User;
use crate::spaces::{SPACES_MANAGE, Space};

/// The board of `space`, made with the default columns on first use.
/// One statement claims it, so two first readers never make two.
///
/// # Errors
///
/// A database error.
pub async fn ensure(space: &Space) -> laravel::Result<Board> {
    if let Some(board) = Board::first_where(Board::space_id.eq(space.id)).await? {
        return Ok(board);
    }
    let (space_id, now) = (
        i64::try_from(space.id).map_err(|_| laravel::abort_with(500, "space ID out of range"))?,
        laravel::now().timestamp(),
    );
    db::transaction(async |_| {
        let made = db::query!(
            "INSERT INTO boards (space_id, version, created_at, updated_at) VALUES ({space_id}, 1, {now}, {now})
             ON CONFLICT (space_id) DO NOTHING"
        )
        .update()
        .await?;
        let board = Board::first_where(Board::space_id.eq(space.id))
            .await?
            .ok_or_else(|| laravel::abort_with(500, "the board was not made"))?;
        if made == 1 {
            store_columns(&board, &[], &rules::default_columns(), &[]).await?;
            store_lanes(
                &board,
                &[],
                &[Lane {
                    name: DEFAULT_LANE.to_owned(),
                    queue: false,
                }],
                &[],
            )
            .await?;
        }
        Ok::<_, laravel::Error>(board)
    })
    .await
}

/// Locks `board` until the transaction ends and raises its version: the
/// writers of one board run one after the other, so a WIP limit holds.
/// Returns the board as it stands under the lock.
///
/// # Errors
///
/// A database error.
pub async fn lock(board: &Board) -> laravel::Result<Board> {
    let id = board.id.cast_signed();
    let version: Option<i64> = db::query!("UPDATE boards SET version = version + 1 WHERE id = {id} RETURNING version")
        .scalar()
        .await?;
    version.ok_or_else(|| laravel::abort_with(500, "the board is gone"))?;
    Board::first_where(Board::id.eq(board.id))
        .await?
        .ok_or_else(|| laravel::abort_with(500, "the board is gone"))
}

/// The free columns of `board` (not derived from fields), in order.
///
/// # Errors
///
/// A database error.
pub async fn columns_of(board: &Board) -> laravel::Result<Vec<BoardColumn>> {
    Ok(BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .order_by(BoardColumn::position)
        .order_by(BoardColumn::id)
        .get()
        .await?
        .into_iter()
        .filter(|column| column.value_key.is_none())
        .collect())
}

/// The rule's view of a stored column.
#[must_use]
pub fn rule_column(column: &BoardColumn) -> Column {
    Column {
        name: column.name.clone(),
        wip_limit: column.wip_limit.and_then(|limit| u32::try_from(limit).ok()),
        split: column.split,
        done: column.done,
    }
}

/// Writes `wanted` as the columns of `board`: `ids[n]` keeps the stored
/// column of that id for the `n`th wanted one (its cards stay), `None` makes
/// a new one; stored columns not kept are removed with their placements.
///
/// # Errors
///
/// A database error.
pub async fn store_columns(
    board: &Board,
    stored: &[BoardColumn],
    wanted: &[Column],
    ids: &[Option<u64>],
) -> laravel::Result<()> {
    let kept: Vec<u64> = ids.iter().flatten().copied().collect();
    for column in stored.iter().filter(|column| !kept.contains(&column.id)) {
        BoardColumn::query()
            .filter(BoardColumn::id.eq(column.id))
            .delete()
            .await?;
    }
    for (position, column) in (0_i32..).zip(wanted) {
        let wip = column.wip_limit.map(u32::cast_signed);
        let id = ids
            .get(usize::try_from(position).unwrap_or(usize::MAX))
            .copied()
            .flatten();
        match stored.iter().find(|row| Some(row.id) == id) {
            Some(row) => {
                let mut row = row.clone();
                laravel::model::update!(row {
                    position: position,
                    name: column.name.clone(),
                    wip_limit: wip,
                    split: column.split,
                    done: column.done
                })
                .await?;
            }
            None => {
                laravel::model::create!(BoardColumn {
                    board_id: board.id,
                    position: position,
                    name: column.name.clone(),
                    wip_limit: wip,
                    split: column.split,
                    done: column.done
                })
                .await?;
            }
        }
    }
    Ok(())
}

/// Writes `wanted` as the lanes of `board`, like [`store_columns`].
///
/// # Errors
///
/// A database error.
pub async fn store_lanes(
    board: &Board,
    stored: &[BoardLane],
    wanted: &[Lane],
    ids: &[Option<u64>],
) -> laravel::Result<()> {
    let kept: Vec<u64> = ids.iter().flatten().copied().collect();
    for lane in stored.iter().filter(|lane| !kept.contains(&lane.id)) {
        BoardLane::query().filter(BoardLane::id.eq(lane.id)).delete().await?;
    }
    for (position, lane) in (0_i32..).zip(wanted) {
        let id = ids
            .get(usize::try_from(position).unwrap_or(usize::MAX))
            .copied()
            .flatten();
        match stored.iter().find(|row| Some(row.id) == id) {
            Some(row) => {
                let mut row = row.clone();
                laravel::model::update!(row {
                    position: position,
                    name: lane.name.clone(),
                    queue: lane.queue
                })
                .await?;
            }
            None => {
                laravel::model::create!(BoardLane {
                    board_id: board.id,
                    position: position,
                    name: lane.name.clone(),
                    queue: lane.queue
                })
                .await?;
            }
        }
    }
    Ok(())
}

/// The rows of a board as the rules see them: columns, lanes and merged
/// cells by index, with the stored rows beside them.
#[derive(Debug, Clone)]
pub struct Layout {
    /// The active columns: the free ones, or on an axis the derived ones.
    pub columns: Vec<BoardColumn>,
    /// Per column: in the axis subset (always for free columns).
    pub selected: Vec<bool>,
    pub lanes: Vec<BoardLane>,
    /// Merged cells that still form a valid rectangle, with their row.
    pub cells: Vec<(BoardCell, Cell)>,
}

impl Layout {
    /// Loads the layout of `board` with the free columns, or with the
    /// derived columns of `active` (stored keys in board order, and whether
    /// each is selected). A merged cell over columns not active stays
    /// dormant; one that no longer fits (its lanes or columns were
    /// reordered into an overlap or a mix of open and done) is left out,
    /// and [`prune_cells`] removes it on the next change.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn load(board: &Board, active: Option<&[(String, bool)]>) -> laravel::Result<Self> {
        let (columns, selected) = match active {
            None => {
                let columns = columns_of(board).await?;
                let selected = vec![true; columns.len()];
                (columns, selected)
            }
            Some(keys) => {
                let rows = BoardColumn::query()
                    .filter(BoardColumn::board_id.eq(board.id))
                    .get()
                    .await?;
                keys.iter()
                    .filter_map(|(key, selected)| {
                        rows.iter()
                            .find(|row| row.value_key.as_deref() == Some(key.as_str()))
                            .map(|row| (row.clone(), *selected))
                    })
                    .unzip()
            }
        };
        let lanes = BoardLane::query()
            .filter(BoardLane::board_id.eq(board.id))
            .order_by(BoardLane::position)
            .order_by(BoardLane::id)
            .get()
            .await?;
        let rows = BoardCell::query()
            .filter(BoardCell::board_id.eq(board.id))
            .order_by(BoardCell::id)
            .get()
            .await?;
        let rule_columns: Vec<Column> = columns.iter().map(rule_column).collect();
        let mut cells: Vec<(BoardCell, Cell)> = Vec::new();
        for row in rows {
            let Some(cell) = rule_cell(&row, &lanes, &columns) else {
                continue;
            };
            let mut all: Vec<Cell> = cells.iter().map(|(_, cell)| cell.clone()).collect();
            all.push(cell);
            if let Ok(mut checked) = ulb_bundle_board::cells::check_cells(all, lanes.len(), &rule_columns)
                && let Some(cell) = checked.pop()
            {
                cells.push((row, cell));
            }
        }
        Ok(Self {
            columns,
            selected,
            lanes,
            cells,
        })
    }

    /// The rule's view of the columns.
    #[must_use]
    pub fn rule_columns(&self) -> Vec<Column> {
        self.columns.iter().map(rule_column).collect()
    }

    /// The merged cells by index.
    #[must_use]
    pub fn rule_cells(&self) -> Vec<Cell> {
        self.cells.iter().map(|(_, cell)| cell.clone()).collect()
    }
}

/// The rectangle of a stored cell by index, corners in any order; `None`
/// when a corner is gone.
fn rule_cell(row: &BoardCell, lanes: &[BoardLane], columns: &[BoardColumn]) -> Option<Cell> {
    let lane = |id: u64| lanes.iter().position(|lane| lane.id == id);
    let column = |id: u64| columns.iter().position(|column| column.id == id);
    let (a, b) = (lane(row.lane_from_id)?, lane(row.lane_to_id)?);
    let (c, d) = (column(row.column_from_id)?, column(row.column_to_id)?);
    Some(Cell {
        name: row.name.clone(),
        lanes: (a.min(b), a.max(b)),
        columns: (c.min(d), c.max(d)),
        wip_limit: row.wip_limit.and_then(|limit| u32::try_from(limit).ok()),
    })
}

/// Removes the merged cells of `board` that `layout` leaves out although
/// all their corners are active; cells over inactive columns stay dormant.
///
/// # Errors
///
/// A database error.
pub async fn prune_cells(board: &Board, layout: &Layout) -> laravel::Result<()> {
    let valid: Vec<u64> = layout.cells.iter().map(|(row, _)| row.id).collect();
    let all = BoardCell::query()
        .filter(BoardCell::board_id.eq(board.id))
        .get()
        .await?;
    for row in all
        .into_iter()
        .filter(|row| !valid.contains(&row.id) && rule_cell(row, &layout.lanes, &layout.columns).is_some())
    {
        BoardCell::query().filter(BoardCell::id.eq(row.id)).delete().await?;
    }
    Ok(())
}

/// The layout of `board` (as stored now) with its cards shaped by its
/// definition: derived columns are made or renamed first.
///
/// # Errors
///
/// A database error.
pub async fn layout_of(board: &Board, space: &Space) -> laravel::Result<(Layout, Shaped)> {
    let shaped = shape(&definition_of(board), space.team_id, items_of(space).await?).await?;
    let active = match &shaped.derived {
        Some(derived) => {
            let keys = sync_columns(board, derived).await?;
            Some(
                keys.into_iter()
                    .zip(derived.iter().map(|column| column.selected))
                    .collect::<Vec<_>>(),
            )
        }
        None => None,
    };
    let layout = Layout::load(board, active.as_deref()).await?;
    Ok((layout, shaped))
}

/// Replaces the merged cells of `board` over the columns of `layout` with
/// `cells`, checked against it; dormant cells over other columns stay.
///
/// # Errors
///
/// A database error.
pub async fn store_cells(board: &Board, layout: &Layout, cells: &[Cell]) -> laravel::Result<()> {
    let stored = BoardCell::query()
        .filter(BoardCell::board_id.eq(board.id))
        .get()
        .await?;
    for row in stored
        .iter()
        .filter(|row| rule_cell(row, &layout.lanes, &layout.columns).is_some())
    {
        BoardCell::query().filter(BoardCell::id.eq(row.id)).delete().await?;
    }
    for cell in cells {
        laravel::model::create!(BoardCell {
            board_id: board.id,
            name: cell.name.clone(),
            lane_from_id: layout.lanes[cell.lanes.0].id,
            lane_to_id: layout.lanes[cell.lanes.1].id,
            column_from_id: layout.columns[cell.columns.0].id,
            column_to_id: layout.columns[cell.columns.1].id,
            wip_limit: cell.wip_limit.map(u32::cast_signed)
        })
        .await?;
    }
    Ok(())
}

/// Where each card stands, and on an axis the other columns a card with
/// several values stands in too (same lane, sub-column "in Arbeit").
#[derive(Debug, Clone, Default)]
pub struct Placements {
    pub places: BTreeMap<u64, Place>,
    pub also: BTreeMap<u64, Vec<usize>>,
}

impl Placements {
    /// The cards in column `column` besides `except`, counting copies.
    #[must_use]
    pub fn in_column(&self, column: usize, except: u64) -> usize {
        self.places
            .iter()
            .filter(|(id, place)| **id != except && place.column == column)
            .count()
            + self
                .also
                .iter()
                .filter(|(id, columns)| **id != except && columns.contains(&column))
                .count()
    }

    /// Every column the card `id` stands in.
    #[must_use]
    pub fn columns_of(&self, id: u64) -> Vec<usize> {
        self.places
            .get(&id)
            .map(|place| place.column)
            .into_iter()
            .chain(self.also.get(&id).into_iter().flatten().copied())
            .collect()
    }
}

/// Where a card stands: lane, column (indices) and part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub lane: usize,
    pub column: usize,
    pub part: Part,
    /// The stored rank, which orders the place if its lane is a queue.
    pub rank: Option<i32>,
}

/// A card as the board shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CardView {
    pub id: u64,
    pub title: String,
    pub state: String,
    pub sync_state: String,
    pub blocked: bool,
    /// Ticked and all entries of the work item's checklist (WI-07).
    pub checklist: [usize; 2],
    /// In how many columns the card stands (a field with several values, #219).
    pub copies: usize,
}

/// One part of a field or merged cell with its cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartView {
    pub key: &'static str,
    pub label: &'static str,
    pub cards: Vec<CardView>,
}

/// The head of a part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartHead {
    pub key: &'static str,
    pub label: &'static str,
}

/// A column with its header; the cards are in the lanes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ColumnView {
    pub id: u64,
    pub name: String,
    pub wip_limit: Option<u32>,
    pub split: bool,
    pub done: bool,
    pub count: usize,
    pub wip: String,
    pub over: bool,
    pub parts: Vec<PartHead>,
    /// Derived from field values (#219): not set up by hand.
    pub derived: bool,
    /// In the axis subset; `false` marks a value outside it ("nicht ausgewählt").
    pub selected: bool,
}

/// The field of a lane in one column, unless a merged cell covers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FieldView {
    pub column_id: u64,
    /// The merged cell that covers this field, by index into `cells`.
    pub cell: Option<usize>,
    pub parts: Vec<PartView>,
}

/// A lane (row) with its fields, one per column.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LaneView {
    pub id: u64,
    pub name: String,
    /// A priority queue: the cards of each place stand in rank order (#28).
    pub queue: bool,
    pub count: usize,
    pub fields: Vec<FieldView>,
}

/// A merged cell with its own WIP limit and its cards (BRD-01).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CellView {
    pub id: u64,
    pub name: String,
    /// The cell's first lane is a queue: its cards stand in rank order.
    pub queue: bool,
    /// First and last lane, first and last column, by index.
    pub lanes: [usize; 2],
    pub columns: [usize; 2],
    pub lane_ids: [u64; 2],
    pub column_ids: [u64; 2],
    pub wip_limit: Option<u32>,
    pub count: usize,
    pub wip: String,
    pub over: bool,
    pub parts: Vec<PartView>,
}

/// The board as the page and both doors show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BoardView {
    pub space: SpaceRef,
    pub version: i64,
    /// The version of the board's definition (#219), 0 before the first.
    pub definition_version: i32,
    /// The labels of the column axis fields; empty for free columns.
    pub axis: Vec<&'static str>,
    pub columns: Vec<ColumnView>,
    pub lanes: Vec<LaneView>,
    pub cells: Vec<CellView>,
    pub may_move: bool,
    pub may_manage: bool,
}

/// The space of a board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceRef {
    pub id: u64,
    pub name: String,
}

/// Where each of `items` stands on `layout` by work item id. A move GitLab
/// has not taken yet counts with the state it asked for, so the card does
/// not jump back meanwhile. A card in a merged cell stands at its anchor.
///
/// # Errors
///
/// A database error.
pub async fn placements(layout: &Layout, shaped: &Shaped) -> laravel::Result<Placements> {
    let items = &shaped.items;
    let ids: Vec<u64> = items.iter().map(|item| item.id).collect();
    let stored: BTreeMap<u64, BoardCard> = if ids.is_empty() {
        BTreeMap::new()
    } else {
        BoardCard::query()
            .filter(BoardCard::work_item_id.is_in(ids))
            .get()
            .await?
            .into_iter()
            .map(|card| (card.work_item_id, card))
            .collect()
    };
    let keys: Vec<Option<String>> = layout.columns.iter().map(|column| column.value_key.clone()).collect();
    let rule_columns = layout.rule_columns();
    let rule_cells = layout.rule_cells();
    let mut placed = Placements::default();
    for item in items {
        let card = stored.get(&item.id);
        let at = card.and_then(|card| {
            let index = layout.columns.iter().position(|column| column.id == card.column_id)?;
            Some((index, Part::parse(&card.part).unwrap_or(Part::Doing)))
        });
        let (column, part) = if shaped.derived.is_some() {
            // On an axis the values place the card: in every column of a key it has.
            let mut columns: Vec<usize> = shaped
                .keys
                .get(&item.id)
                .into_iter()
                .flatten()
                .filter_map(|key| {
                    let text = super::definition::key_text(key);
                    keys.iter().position(|stored| stored.as_deref() == Some(text.as_str()))
                })
                .collect();
            columns.dedup();
            let Some(&first) = columns.first() else {
                continue;
            };
            let column = at.map_or(
                first,
                |(stored, _)| if columns.contains(&stored) { stored } else { first },
            );
            columns.retain(|other| *other != column);
            if !columns.is_empty() {
                placed.also.insert(item.id, columns);
            }
            // Value columns are made without sub-columns and cannot be split.
            (column, Part::Doing)
        } else {
            let state = match card {
                Some(card) if item.sync_state == "pending" => card.state.as_str(),
                _ => item.state.as_str(),
            };
            let Some(place) = rules::place(&rule_columns, state, at) else {
                continue;
            };
            place
        };
        let lane = card
            .and_then(|card| card.lane_id)
            .and_then(|id| layout.lanes.iter().position(|lane| lane.id == id))
            .unwrap_or(0);
        let (lane, column) =
            cell_at(&rule_cells, lane, column).map_or((lane, column), |index| rule_cells[index].anchor());
        let rank = card.and_then(|card| card.rank);
        placed.places.insert(
            item.id,
            Place {
                lane,
                column,
                part,
                rank,
            },
        );
    }
    Ok(placed)
}

/// The newest work items of `space`'s team, at most [`rules::CARDS`].
///
/// # Errors
///
/// A database error.
pub async fn items_of(space: &Space) -> laravel::Result<Vec<WorkItem>> {
    WorkItem::query()
        .filter(WorkItem::org_unit_id.eq(space.team_id))
        .order_by(WorkItem::id.desc())
        .limit(rules::CARDS)
        .get()
        .await
}

/// Ticked and all checklist entries of each of `items` that has any.
async fn checklists_of(items: &[WorkItem]) -> laravel::Result<BTreeMap<u64, [usize; 2]>> {
    let ids: Vec<u64> = items.iter().map(|item| item.id).collect();
    let mut counts: BTreeMap<u64, [usize; 2]> = BTreeMap::new();
    if ids.is_empty() {
        return Ok(counts);
    }
    let entries = ChecklistEntry::query()
        .filter(ChecklistEntry::artifact_prefix.eq(PREFIX) & ChecklistEntry::artifact_number.is_in(ids))
        .get()
        .await?;
    for entry in entries {
        let count = counts.entry(entry.artifact_number).or_default();
        count[0] += usize::from(entry.done);
        count[1] += 1;
    }
    Ok(counts)
}

/// Whether `user` holds `permission` on the team of `space`.
async fn holds(user: &User, permission: &str, space: &Space) -> laravel::Result<bool> {
    let tree = crate::org::load_tree().await?;
    Ok(crate::roles::actor(user.id)
        .await?
        .holds(&tree, permission, space.team_id))
}

fn parts_of(parts: &[Part]) -> Vec<PartView> {
    parts
        .iter()
        .map(|part| PartView {
            key: part.key(),
            label: part.label(),
            cards: Vec::new(),
        })
        .collect()
}

fn slot(parts: &[PartView], part: Part) -> usize {
    usize::from(part == Part::Done && parts.len() > 1)
}

/// The board of `space` for `user`, who sees the space.
///
/// # Errors
///
/// A database error.
pub async fn view(user: &User, space: &Space) -> laravel::Result<BoardView> {
    let board = ensure(space).await?;
    let (layout, shaped) = layout_of(&board, space).await?;
    let placed = placements(&layout, &shaped).await?;
    let places = &placed.places;
    let items = shaped.items;
    let ids: Vec<u64> = items.iter().map(|item| item.id).collect();
    let blocked = crate::bundles::work_items::links::blocked_among(&ids).await?;
    let checklists = checklists_of(&items).await?;
    let rule_columns = layout.rule_columns();
    let rule_cells = layout.rule_cells();
    let mut cells: Vec<CellView> = layout
        .cells
        .iter()
        .map(|(row, cell)| CellView {
            id: row.id,
            name: cell.name.clone(),
            queue: layout.lanes[cell.lanes.0].queue,
            lanes: [cell.lanes.0, cell.lanes.1],
            columns: [cell.columns.0, cell.columns.1],
            lane_ids: [layout.lanes[cell.lanes.0].id, layout.lanes[cell.lanes.1].id],
            column_ids: [layout.columns[cell.columns.0].id, layout.columns[cell.columns.1].id],
            wip_limit: cell.wip_limit,
            count: 0,
            wip: String::new(),
            over: false,
            parts: parts_of(rule_columns[cell.columns.0].parts()),
        })
        .collect();
    let mut lanes: Vec<LaneView> = layout
        .lanes
        .iter()
        .enumerate()
        .map(|(lane, row)| LaneView {
            id: row.id,
            name: row.name.clone(),
            queue: row.queue,
            count: 0,
            fields: layout
                .columns
                .iter()
                .enumerate()
                .map(|(column, stored)| FieldView {
                    column_id: stored.id,
                    cell: cell_at(&rule_cells, lane, column),
                    parts: parts_of(rule_columns[column].parts()),
                })
                .collect(),
        })
        .collect();
    let mut column_counts = vec![0_usize; layout.columns.len()];
    for item in items {
        let Some(&place) = places.get(&item.id) else {
            continue;
        };
        let also = placed.also.get(&item.id).cloned().unwrap_or_default();
        let card = CardView {
            id: item.id,
            blocked: blocked.contains(&item.id),
            checklist: checklists.get(&item.id).copied().unwrap_or_default(),
            copies: 1 + also.len(),
            title: item.title,
            state: item.state,
            sync_state: item.sync_state,
        };
        if let Some(lane) = lanes.get_mut(place.lane) {
            lane.count += 1;
        }
        let spots =
            std::iter::once((place.column, place.part)).chain(also.into_iter().map(|column| (column, Part::Doing)));
        for (column, part) in spots {
            if let Some(count) = column_counts.get_mut(column) {
                *count += 1;
            }
            let parts = match cell_at(&rule_cells, place.lane, column) {
                Some(index) => cells.get_mut(index).map(|cell| &mut cell.parts),
                None => lanes
                    .get_mut(place.lane)
                    .and_then(|lane| lane.fields.get_mut(column))
                    .map(|field| &mut field.parts),
            };
            if let Some(parts) = parts {
                let at = slot(parts, part);
                if let Some(target) = parts.get_mut(at)
                    && !target.cards.iter().any(|shown| shown.id == card.id)
                {
                    target.cards.push(card.clone());
                }
            }
        }
    }
    // Queue lanes and their merged cells stand in rank order (#28).
    let order = |parts: &mut Vec<PartView>| {
        for part in parts {
            part.cards.sort_by(|a, b| {
                let ranked = |card: &CardView| Ranked {
                    id: card.id,
                    rank: places.get(&card.id).and_then(|place| place.rank),
                };
                queue_order(&ranked(a), &ranked(b))
            });
        }
    };
    for lane in lanes.iter_mut().filter(|lane| lane.queue) {
        for field in &mut lane.fields {
            order(&mut field.parts);
        }
    }
    for cell in cells.iter_mut().filter(|cell| cell.queue) {
        order(&mut cell.parts);
    }
    for cell in &mut cells {
        let wip = Wip {
            count: cell.parts.iter().map(|part| part.cards.len()).sum(),
            limit: cell.wip_limit,
        };
        cell.count = wip.count;
        cell.wip = wip.label();
        cell.over = wip.over();
    }
    let columns = layout
        .columns
        .iter()
        .zip(&rule_columns)
        .zip(column_counts)
        .zip(&layout.selected)
        .map(|(((stored, rule), count), selected)| {
            let wip = Wip {
                count,
                limit: rule.wip_limit,
            };
            ColumnView {
                id: stored.id,
                name: stored.name.clone(),
                wip_limit: rule.wip_limit,
                split: rule.split,
                done: rule.done,
                count,
                wip: wip.label(),
                over: wip.over(),
                derived: stored.value_key.is_some(),
                selected: *selected,
                parts: rule
                    .parts()
                    .iter()
                    .map(|part| PartHead {
                        key: part.key(),
                        label: part.label(),
                    })
                    .collect(),
            }
        })
        .collect();
    Ok(BoardView {
        space: SpaceRef {
            id: space.id,
            name: space.name.clone(),
        },
        version: board.version,
        definition_version: board.definition_version,
        axis: definition_of(&board)
            .axis
            .map(|axis| {
                axis.fields
                    .iter()
                    .filter_map(|key| crate::registry::fields::field(key).map(|field| field.label))
                    .collect()
            })
            .unwrap_or_default(),
        columns,
        lanes,
        cells,
        may_move: holds(user, ITEMS_WRITE, space).await?,
        may_manage: holds(user, SPACES_MANAGE, space).await?,
    })
}

/// How far the project of a service draft is (SLC-09.7): of the work
/// items the space's board shows, those it places in a done column, by
/// the same rule as the board.
async fn progress(space_id: u64) -> laravel::Result<crate::registry::tallies::Tally> {
    let Some(space) = Space::find(space_id).await? else {
        return Ok(crate::registry::tallies::Tally::default());
    };
    let (layout, shaped) = layout_of(&ensure(&space).await?, &space).await?;
    let items = &shaped.items;
    let placed = placements(&layout, &shaped).await?;
    let done = placed
        .places
        .values()
        .filter(|place| layout.columns.get(place.column).is_some_and(|column| column.done))
        .count();
    Ok(crate::registry::tallies::Tally {
        done: u64::try_from(done).unwrap_or(u64::MAX),
        total: u64::try_from(items.len()).unwrap_or(u64::MAX),
    })
}

inventory::submit! {
    crate::registry::tallies::SpaceTally {
        bundle: super::KEY,
        key: "progress",
        tally: |space_id| Box::pin(progress(space_id)),
    }
}
