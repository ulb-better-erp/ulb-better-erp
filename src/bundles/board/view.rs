//! Reading a board: made on first use with the default columns, its
//! columns, where each card stands and the WIP state of each column. The
//! page and both doors read with these functions.

use std::collections::BTreeMap;

use laravel::db;
use serde::Serialize;
use ulb_bundle_board::{self as rules, Column, Part, Wip};

use super::{Board, BoardCard, BoardColumn};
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
        }
        Ok::<_, laravel::Error>(board)
    })
    .await
}

/// Locks `board` until the transaction ends and raises its version: the
/// writers of one board run one after the other, so a WIP limit holds.
///
/// # Errors
///
/// A database error.
pub async fn lock(board: &Board) -> laravel::Result<i64> {
    let id = board.id.cast_signed();
    let version: Option<i64> = db::query!("UPDATE boards SET version = version + 1 WHERE id = {id} RETURNING version")
        .scalar()
        .await?;
    version.ok_or_else(|| laravel::abort_with(500, "the board is gone"))
}

/// The columns of `board`, in order.
///
/// # Errors
///
/// A database error.
pub async fn columns_of(board: &Board) -> laravel::Result<Vec<BoardColumn>> {
    BoardColumn::query()
        .filter(BoardColumn::board_id.eq(board.id))
        .order_by(BoardColumn::position)
        .order_by(BoardColumn::id)
        .get()
        .await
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
}

/// One part of a column with its cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PartView {
    pub key: &'static str,
    pub label: &'static str,
    pub cards: Vec<CardView>,
}

/// A column with its header and parts.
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
    pub parts: Vec<PartView>,
}

/// The board as the page and both doors show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BoardView {
    pub space: SpaceRef,
    pub version: i64,
    pub columns: Vec<ColumnView>,
    pub may_move: bool,
    pub may_manage: bool,
}

/// The space of a board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceRef {
    pub id: u64,
    pub name: String,
}

/// Where each of `items` stands on `columns`: (column index, part) by work
/// item id. A move GitLab has not taken yet counts with the state it asked
/// for, so the card does not jump back meanwhile.
pub async fn placements(columns: &[BoardColumn], items: &[WorkItem]) -> laravel::Result<BTreeMap<u64, (usize, Part)>> {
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
    let rule_columns: Vec<Column> = columns.iter().map(rule_column).collect();
    let mut places = BTreeMap::new();
    for item in items {
        let card = stored.get(&item.id);
        let at = card.and_then(|card| {
            let index = columns.iter().position(|column| column.id == card.column_id)?;
            Some((index, Part::parse(&card.part).unwrap_or(Part::Doing)))
        });
        let state = match card {
            Some(card) if item.sync_state == "pending" => card.state.as_str(),
            _ => item.state.as_str(),
        };
        if let Some(place) = rules::place(&rule_columns, state, at) {
            places.insert(item.id, place);
        }
    }
    Ok(places)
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

/// The board of `space` for `user`, who sees the space.
///
/// # Errors
///
/// A database error.
pub async fn view(user: &User, space: &Space) -> laravel::Result<BoardView> {
    let board = ensure(space).await?;
    let columns = columns_of(&board).await?;
    let items = items_of(space).await?;
    // A flagged or deleted work item is no card for this viewer (#591).
    let items = crate::v4_flags::retain_visible(user.id, PREFIX, items, |item| item.id).await?;
    let places = placements(&columns, &items).await?;
    let blocked =
        crate::bundles::work_items::links::blocked_among(&items.iter().map(|item| item.id).collect::<Vec<_>>()).await?;
    let checklists = checklists_of(&items).await?;
    let mut views: Vec<ColumnView> = columns
        .iter()
        .map(|column| {
            let rule = rule_column(column);
            ColumnView {
                id: column.id,
                name: column.name.clone(),
                wip_limit: rule.wip_limit,
                split: column.split,
                done: column.done,
                count: 0,
                wip: String::new(),
                over: false,
                parts: rule
                    .parts()
                    .iter()
                    .map(|part| PartView {
                        key: part.key(),
                        label: part.label(),
                        cards: Vec::new(),
                    })
                    .collect(),
            }
        })
        .collect();
    for item in items {
        let Some(&(index, part)) = places.get(&item.id) else {
            continue;
        };
        let Some(column) = views.get_mut(index) else {
            continue;
        };
        let slot = usize::from(part == Part::Done && column.split);
        if let Some(target) = column.parts.get_mut(slot) {
            target.cards.push(CardView {
                id: item.id,
                blocked: blocked.contains(&item.id),
                checklist: checklists.get(&item.id).copied().unwrap_or_default(),
                title: item.title,
                state: item.state,
                sync_state: item.sync_state,
            });
        }
    }
    for column in &mut views {
        let count = column.parts.iter().map(|part| part.cards.len()).sum();
        let wip = Wip {
            count,
            limit: column.wip_limit,
        };
        column.count = count;
        column.wip = wip.label();
        column.over = wip.over();
    }
    Ok(BoardView {
        space: SpaceRef {
            id: space.id,
            name: space.name.clone(),
        },
        version: board.version,
        columns: views,
        may_move: holds(user, ITEMS_WRITE, space).await?,
        may_manage: holds(user, SPACES_MANAGE, space).await?,
    })
}
