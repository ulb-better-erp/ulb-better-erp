//! Lanes and merged cells (#27, BRD-01): a board is a grid of lanes x
//! columns; a merged cell is a rectangle of that grid, horizontal (one
//! lane over several columns, a queue over "Eingang" and "Analyse") or
//! vertical (one column over several lanes, a shared review) or both
//! (open point R2). Cards in a merged cell count toward its own WIP limit.

use crate::{BoardError, Column, MAX_NAME_CHARS, MAX_WIP};

/// Most lanes one board has (the same limit as columns).
pub const MAX_LANES: usize = 100;

/// Most merged cells one board has.
pub const MAX_CELLS: usize = 100;

/// A lane as a manager defines it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lane {
    /// The name at the start of the row.
    pub name: String,
    /// A priority queue: its cards are ordered by rank (#28, BRD-02).
    pub queue: bool,
}

/// The name of the lane of a board no manager has set up yet.
pub const DEFAULT_LANE: &str = "Alle Karten";

/// A merged cell: lanes `lanes.0..=lanes.1` x columns
/// `columns.0..=columns.1`, by index in board order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    /// Shown in the cell; may be empty.
    pub name: String,
    /// First and last lane.
    pub lanes: (usize, usize),
    /// First and last column.
    pub columns: (usize, usize),
    /// The WIP limit of the whole cell.
    pub wip_limit: Option<u32>,
}

impl Cell {
    /// Whether the cell covers lane `lane`, column `column`.
    #[must_use]
    pub const fn covers(&self, lane: usize, column: usize) -> bool {
        self.lanes.0 <= lane && lane <= self.lanes.1 && self.columns.0 <= column && column <= self.columns.1
    }

    /// Lanes and columns the cell spans.
    #[must_use]
    pub const fn span(&self) -> (usize, usize) {
        (self.lanes.1 - self.lanes.0 + 1, self.columns.1 - self.columns.0 + 1)
    }

    /// Where a card dropped into the cell stands: its first lane and column.
    #[must_use]
    pub const fn anchor(&self) -> (usize, usize) {
        (self.lanes.0, self.columns.0)
    }
}

/// Why lanes or merged cells are refused. German: shown as they are.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CellError {
    /// No lane, or more than [`MAX_LANES`].
    #[error("Ein Board hat 1 bis 100 Zeilen.")]
    LaneCount,
    /// A lane name is empty or too long.
    #[error("Ein Zeilenname hat 1 bis 60 Zeichen.")]
    LaneName,
    /// Two lanes have the same name.
    #[error("Die Zeile „{0}“ gibt es zweimal.")]
    DuplicateLane(String),
    /// More than [`MAX_CELLS`] merged cells.
    #[error("Ein Board hat höchstens 100 verbundene Zellen.")]
    CellCount,
    /// A cell name is too long.
    #[error("Der Name einer verbundenen Zelle hat höchstens 60 Zeichen.")]
    CellName,
    /// A cell lies outside the grid or is reversed.
    #[error("Eine verbundene Zelle liegt außerhalb des Boards.")]
    Outside,
    /// A "merged" cell of one lane and one column.
    #[error("Eine verbundene Zelle umfasst mindestens zwei Felder.")]
    Single,
    /// Two cells overlap.
    #[error("Verbundene Zellen dürfen sich nicht überlappen.")]
    Overlap,
    /// A cell over open and done columns: a card in it would have no state.
    #[error("Eine verbundene Zelle verbindet keine offenen mit erledigten Spalten.")]
    MixedDone,
    /// A WIP limit outside 1 to [`MAX_WIP`].
    #[error("Eine WIP-Grenze liegt zwischen 1 und 999.")]
    Wip,
}

/// Checks lane names: trimmed, 1 to [`MAX_NAME_CHARS`] characters, unique
/// ignoring case, 1 to [`MAX_LANES`] lanes.
///
/// # Errors
///
/// The first [`CellError`] found.
pub fn check_lanes(lanes: Vec<Lane>) -> Result<Vec<Lane>, CellError> {
    if lanes.is_empty() || lanes.len() > MAX_LANES {
        return Err(CellError::LaneCount);
    }
    let mut checked: Vec<Lane> = Vec::with_capacity(lanes.len());
    for lane in lanes {
        let name = lane.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(CellError::LaneName);
        }
        if checked
            .iter()
            .any(|seen| seen.name.to_lowercase() == name.to_lowercase())
        {
            return Err(CellError::DuplicateLane(name));
        }
        checked.push(Lane { name, ..lane });
    }
    Ok(checked)
}

/// Checks merged cells on a grid of `lanes` x `columns`: inside, at least
/// two fields, no overlap, not over open and done columns together.
///
/// # Errors
///
/// The first [`CellError`] found.
pub fn check_cells(cells: Vec<Cell>, lanes: usize, columns: &[Column]) -> Result<Vec<Cell>, CellError> {
    if cells.len() > MAX_CELLS {
        return Err(CellError::CellCount);
    }
    let mut checked: Vec<Cell> = Vec::with_capacity(cells.len());
    for cell in cells {
        let name = cell.name.trim().to_owned();
        if name.chars().count() > MAX_NAME_CHARS {
            return Err(CellError::CellName);
        }
        let (lane_from, lane_to) = cell.lanes;
        let (column_from, column_to) = cell.columns;
        if lane_from > lane_to || lane_to >= lanes || column_from > column_to || column_to >= columns.len() {
            return Err(CellError::Outside);
        }
        if cell.span() == (1, 1) {
            return Err(CellError::Single);
        }
        if cell.wip_limit.is_some_and(|limit| limit == 0 || limit > MAX_WIP) {
            return Err(CellError::Wip);
        }
        let first_done = columns[column_from].done;
        if columns[column_from..=column_to]
            .iter()
            .any(|column| column.done != first_done)
        {
            return Err(CellError::MixedDone);
        }
        let overlaps = checked.iter().any(|other| {
            other.lanes.0 <= lane_to
                && lane_from <= other.lanes.1
                && other.columns.0 <= column_to
                && column_from <= other.columns.1
        });
        if overlaps {
            return Err(CellError::Overlap);
        }
        checked.push(Cell { name, ..cell });
    }
    Ok(checked)
}

/// The merged cell that covers lane `lane`, column `column`, if any.
#[must_use]
pub fn cell_at(cells: &[Cell], lane: usize, column: usize) -> Option<usize> {
    cells.iter().position(|cell| cell.covers(lane, column))
}

/// Checks a drop into `cell`, where `others` is the number of cards in it
/// besides the dropped one.
///
/// # Errors
///
/// [`BoardError::CellFull`] naming the cell if it has a name.
pub fn check_cell_room(cell: &Cell, others: usize) -> Result<(), BoardError> {
    match cell.wip_limit {
        Some(limit) if others >= limit as usize => Err(BoardError::CellFull {
            label: if cell.name.is_empty() {
                "Die verbundene Zelle".to_owned()
            } else {
                format!("Die verbundene Zelle „{}“", cell.name)
            },
            limit,
        }),
        _ => Ok(()),
    }
}

#[cfg(test)]
#[path = "cells_tests.rs"]
mod tests;
