//! Bundle `board` (#25, slice #26: BRD-03, BRD-04, BRD-05): the Kanban
//! board of a space. Its cards are the work items of the space's team;
//! the board keeps only its columns and where each card stands
//! (`okf/architecture/board.md`). This crate holds the rules free of the
//! web framework, the glue is `app::bundles::board`.

pub mod axis;
pub mod cells;
pub mod queue;

/// The bundle's key.
pub const KEY: &str = "board";

/// Most columns one board has: the board must stay inside the read budget
/// (`okf/requirements/flexible-boards.md`, limit).
pub const MAX_COLUMNS: usize = 100;

/// Most characters of a column name.
pub const MAX_NAME_CHARS: usize = 60;

/// Highest WIP limit a column takes.
pub const MAX_WIP: u32 = 999;

/// Most cards the board shows, newest first (as the cards of a space).
pub const CARDS: u64 = 500;

/// Where a card stands inside a split column (BRD-03): "in Arbeit" or
/// "fertig". A column that is not split has only [`Part::Doing`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// Being worked on.
    Doing,
    /// Finished in this column, waiting to be pulled on.
    Done,
}

impl Part {
    /// Both parts, in board order.
    pub const ALL: [Self; 2] = [Self::Doing, Self::Done];

    /// The stored and sent key: `doing`, `done`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Doing => "doing",
            Self::Done => "done",
        }
    }

    /// The German label of the sub-column.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Doing => "in Arbeit",
            Self::Done => "fertig",
        }
    }

    /// The part with key `key`.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.key() == key)
    }
}

/// One column as a manager defines it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    /// The name in the header.
    pub name: String,
    /// The WIP limit in the header (BRD-04), `None` for no limit.
    pub wip_limit: Option<u32>,
    /// Whether the column has the sub-columns "in Arbeit" and "fertig".
    pub split: bool,
    /// Whether a card here is done: its GitLab issue is closed.
    pub done: bool,
}

impl Column {
    /// A column without limit and sub-columns.
    #[must_use]
    pub fn plain(name: &str, done: bool) -> Self {
        Self {
            name: name.to_owned(),
            wip_limit: None,
            split: false,
            done,
        }
    }

    /// The parts a card may take here.
    #[must_use]
    pub fn parts(&self) -> &'static [Part] {
        if self.split { &Part::ALL } else { &[Part::Doing] }
    }

    /// The column as the history names it: the name, with " (fertig)" for
    /// the done part of a split column.
    #[must_use]
    pub fn step_name(&self, part: Part) -> String {
        if self.split && part == Part::Done {
            format!("{} ({})", self.name, Part::Done.label())
        } else {
            self.name.clone()
        }
    }
}

/// The columns of a board no manager has set up yet.
#[must_use]
pub fn default_columns() -> Vec<Column> {
    vec![
        Column::plain("Bereit", false),
        Column {
            name: "In Arbeit".to_owned(),
            wip_limit: Some(3),
            split: true,
            done: false,
        },
        Column::plain("Erledigt", true),
    ]
}

/// Why a board definition or a move is refused. The messages are German:
/// they are shown as they are.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BoardError {
    /// No column, or more than [`MAX_COLUMNS`].
    #[error("Ein Board hat 1 bis 100 Spalten.")]
    ColumnCount,
    /// A name is empty or too long.
    #[error("Ein Spaltenname hat 1 bis 60 Zeichen.")]
    Name,
    /// Two columns have the same name.
    #[error("Die Spalte „{0}“ gibt es zweimal.")]
    Duplicate(String),
    /// A WIP limit outside 1 to [`MAX_WIP`].
    #[error("Eine WIP-Grenze liegt zwischen 1 und 999.")]
    Wip,
    /// No column for open work.
    #[error("Das Board braucht eine Spalte für offene Arbeit.")]
    NoOpenColumn,
    /// No column for done work.
    #[error("Das Board braucht eine Spalte für erledigte Arbeit.")]
    NoDoneColumn,
    /// The part does not exist in the target column.
    #[error("Die Spalte „{0}“ hat keine Unterspalten.")]
    NoParts(String),
    /// The drop would exceed the WIP limit (BRD-04).
    #[error("Die Spalte „{name}“ ist voll: WIP-Grenze {limit}.")]
    WipFull {
        /// The column.
        name: String,
        /// Its limit.
        limit: u32,
    },
    /// The drop would exceed the WIP limit of a merged cell (BRD-01).
    #[error("{label} ist voll: WIP-Grenze {limit}.")]
    CellFull {
        /// "Die verbundene Zelle", with its name if it has one.
        label: String,
        /// Its limit.
        limit: u32,
    },
}

impl BoardError {
    /// The HTTP status, the same on REST and MCP: `409` for a full column,
    /// `422` for the rest.
    #[must_use]
    pub const fn status(&self) -> u16 {
        match self {
            Self::WipFull { .. } | Self::CellFull { .. } => 409,
            _ => 422,
        }
    }
}

/// Checks a definition as a manager sends it: names trimmed, 1 to
/// [`MAX_NAME_CHARS`] characters, unique ignoring case; limits 1 to
/// [`MAX_WIP`]; at least one open and one done column.
///
/// # Errors
///
/// The first [`BoardError`] found.
pub fn check_columns(columns: Vec<Column>) -> Result<Vec<Column>, BoardError> {
    if columns.is_empty() || columns.len() > MAX_COLUMNS {
        return Err(BoardError::ColumnCount);
    }
    let mut checked: Vec<Column> = Vec::with_capacity(columns.len());
    for column in columns {
        let name = column.name.trim().to_owned();
        if name.is_empty() || name.chars().count() > MAX_NAME_CHARS {
            return Err(BoardError::Name);
        }
        if checked
            .iter()
            .any(|seen| seen.name.to_lowercase() == name.to_lowercase())
        {
            return Err(BoardError::Duplicate(name));
        }
        if column.wip_limit.is_some_and(|limit| limit == 0 || limit > MAX_WIP) {
            return Err(BoardError::Wip);
        }
        checked.push(Column { name, ..column });
    }
    if !checked.iter().any(|column| !column.done) {
        return Err(BoardError::NoOpenColumn);
    }
    if !checked.iter().any(|column| column.done) {
        return Err(BoardError::NoDoneColumn);
    }
    Ok(checked)
}

/// Whether a GitLab state means done.
#[must_use]
pub fn is_closed(state: &str) -> bool {
    state == "closed"
}

/// Where a card stands: at its stored place while that agrees with its
/// GitLab state; else in the first column that does (closed in GitLab:
/// the first done column; open: the first open column). So a change made
/// in GitLab moves the card, and no card is ever hidden.
///
/// `stored` is the index of the stored column and the stored part.
#[must_use]
pub fn place(columns: &[Column], state: &str, stored: Option<(usize, Part)>) -> Option<(usize, Part)> {
    let done = is_closed(state);
    if let Some((index, part)) = stored
        && let Some(column) = columns.get(index)
        && column.done == done
    {
        let part = if column.parts().contains(&part) {
            part
        } else {
            Part::Doing
        };
        return Some((index, part));
    }
    columns
        .iter()
        .position(|column| column.done == done)
        .map(|index| (index, Part::Doing))
}

/// The WIP state of a column with `count` cards, as its header shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wip {
    /// Cards in the column, both parts.
    pub count: usize,
    /// The limit, if any.
    pub limit: Option<u32>,
}

impl Wip {
    /// Whether the column holds more cards than its limit (reached through
    /// GitLab or a lowered limit; a drop never exceeds it).
    #[must_use]
    pub fn over(self) -> bool {
        self.limit.is_some_and(|limit| self.count > limit as usize)
    }

    /// The header text: `2 von 3`, or the count alone without limit.
    #[must_use]
    pub fn label(self) -> String {
        match self.limit {
            Some(limit) => format!("{} von {limit}", self.count),
            None => self.count.to_string(),
        }
    }
}

/// Checks a drop of a card into `column` at `part`, where `others` is the
/// number of cards in that column besides the dropped one: the part must
/// exist there, and the column must have room (a move between the parts
/// of one column never counts twice).
///
/// # Errors
///
/// [`BoardError::NoParts`] or [`BoardError::WipFull`].
pub fn check_drop(column: &Column, part: Part, others: usize) -> Result<(), BoardError> {
    if !column.parts().contains(&part) {
        return Err(BoardError::NoParts(column.name.clone()));
    }
    match column.wip_limit {
        Some(limit) if others >= limit as usize => Err(BoardError::WipFull {
            name: column.name.clone(),
            limit,
        }),
        _ => Ok(()),
    }
}

/// The GitLab state a move asks for: `closed` into a done column, `opened`
/// out of one; `None` when the state stays.
#[must_use]
pub fn state_after(current: &str, target: &Column) -> Option<&'static str> {
    match (is_closed(current), target.done) {
        (false, true) => Some("closed"),
        (true, false) => Some("opened"),
        _ => None,
    }
}

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
