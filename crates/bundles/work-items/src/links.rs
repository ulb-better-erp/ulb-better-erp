//! Links between work items (WI-05, #23): the link types of GitLab, "blocks",
//! "is blocked by" and "relates to". A link is stored once: `blocks` from
//! the blocking to the blocked item, `relates` from the smaller to the
//! larger number, so each pair has one row per kind whichever side made it.

use std::fmt;

/// Most links one work item has; more is a mass action.
pub const MAX_LINKS: usize = 50;

/// A link as one side sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// This item blocks the other one.
    Blocks,
    /// The other item blocks this one.
    IsBlockedBy,
    /// Both relate, no direction.
    RelatesTo,
}

impl LinkKind {
    /// Every kind, in the order the page offers them.
    pub const ALL: [Self; 3] = [Self::Blocks, Self::IsBlockedBy, Self::RelatesTo];

    /// The key on both doors: `blocks`, `is_blocked_by`, `relates_to`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::IsBlockedBy => "is_blocked_by",
            Self::RelatesTo => "relates_to",
        }
    }

    /// The kind for `key`, `None` for an unknown one.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }
}

impl fmt::Display for LinkKind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.key())
    }
}

/// The stored kind of a link row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    /// `from` blocks `to`.
    Blocks,
    /// `from` and `to` relate; `from` < `to`.
    Relates,
}

impl Stored {
    /// The stored key: `blocks` or `relates`.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Blocks => "blocks",
            Self::Relates => "relates",
        }
    }

    /// The stored kind for `key`, `None` for an unknown one.
    #[must_use]
    pub fn parse(key: &str) -> Option<Self> {
        [Self::Blocks, Self::Relates].into_iter().find(|kind| kind.key() == key)
    }
}

/// A row to store: `from`, `to` and the stored kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub from: u64,
    pub to: u64,
    pub kind: Stored,
}

/// Why a link is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LinkError {
    /// A work item cannot be linked with itself.
    #[error("Ein Arbeitspaket kann nicht mit sich selbst verknüpft werden.")]
    SelfLink,
    /// Not one of the three kinds.
    #[error("Unbekannte Art der Verknüpfung: erlaubt sind blocks, is_blocked_by und relates_to.")]
    UnknownKind,
    /// The item has [`MAX_LINKS`] already.
    #[error("Ein Arbeitspaket hat höchstens 50 Verknüpfungen.")]
    TooMany,
    /// The pair is linked this way already.
    #[error("Diese Arbeitspakete sind schon so verknüpft.")]
    Duplicate,
    /// The other item blocks this one already: both ways is a deadlock.
    #[error("Die Arbeitspakete würden sich gegenseitig blockieren.")]
    Cycle,
}

impl LinkError {
    /// `422`, except `409` for a link that exists already.
    #[must_use]
    pub const fn status(self) -> u16 {
        match self {
            Self::Duplicate => 409,
            _ => 422,
        }
    }
}

/// The row that stores a link `kind` made on item `this` towards `other`.
///
/// # Errors
///
/// [`LinkError::SelfLink`] when both are the same item.
pub const fn row(this: u64, other: u64, kind: LinkKind) -> Result<Row, LinkError> {
    if this == other {
        return Err(LinkError::SelfLink);
    }
    Ok(match kind {
        LinkKind::Blocks => Row {
            from: this,
            to: other,
            kind: Stored::Blocks,
        },
        LinkKind::IsBlockedBy => Row {
            from: other,
            to: this,
            kind: Stored::Blocks,
        },
        LinkKind::RelatesTo => {
            let (from, to) = if this < other { (this, other) } else { (other, this) };
            Row {
                from,
                to,
                kind: Stored::Relates,
            }
        }
    })
}

/// How item `this` sees a stored `row`: the other item and the kind;
/// `None` when the row does not touch `this`.
#[must_use]
pub fn seen_from(this: u64, row: Row) -> Option<(u64, LinkKind)> {
    match row.kind {
        Stored::Blocks if row.from == this => Some((row.to, LinkKind::Blocks)),
        Stored::Blocks if row.to == this => Some((row.from, LinkKind::IsBlockedBy)),
        Stored::Relates if row.from == this => Some((row.to, LinkKind::RelatesTo)),
        Stored::Relates if row.to == this => Some((row.from, LinkKind::RelatesTo)),
        _ => None,
    }
}

/// Whether `new` may join the rows of the item: not twice, not over
/// [`MAX_LINKS`], and no block both ways.
///
/// # Errors
///
/// [`LinkError::Duplicate`], [`LinkError::Cycle`], [`LinkError::TooMany`].
pub fn check_new(existing: &[Row], new: Row) -> Result<(), LinkError> {
    if existing.contains(&new) {
        return Err(LinkError::Duplicate);
    }
    let reverse = Row {
        from: new.to,
        to: new.from,
        kind: Stored::Blocks,
    };
    if new.kind == Stored::Blocks && existing.contains(&reverse) {
        return Err(LinkError::Cycle);
    }
    if existing.len() >= MAX_LINKS {
        return Err(LinkError::TooMany);
    }
    Ok(())
}

/// Whether an item is blocked: another item that is not done blocks it
/// (a hint on its card). `blockers` are the states of the items that block
/// it.
#[must_use]
pub fn is_blocked<'a>(blockers: impl IntoIterator<Item = &'a str>) -> bool {
    blockers.into_iter().any(|state| state != "closed")
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod tests;
