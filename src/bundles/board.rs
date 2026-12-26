//! Bundle `board` (#25, slice #26: BRD-03, BRD-04, BRD-05;
//! `okf/architecture/board.md`): the Kanban board of a space. Its cards
//! are the work items of the space's team (bundle `work-items`, public API
//! only); the board keeps its columns and where each card stands. The pure
//! rules are in the crate `ulb-bundle-board`.
//!
//! * **Who sees the board:** who sees the space, else `404`.
//! * **Who moves a card:** who may change the work item
//!   (`gitlab_sync.items.write` on its team), else `403`.
//! * **Who sets up the columns:** `spaces.manage` on the space's team.
//! * **GitLab:** a move into a done column closes the issue, out of one
//!   reopens it, through the outbox; the move is in the work item's
//!   history with its column (flow, WI-07).

mod commands;
mod definition;
mod demo;
mod models;
mod page;
mod setup;
mod view;

use ulb_core::{Classified, InformationClass};

pub use models::{Board, BoardCard, BoardCell, BoardColumn, BoardDefinition, BoardLane};
pub use view::{BoardView, CardView, ColumnView};

use crate::registry::BundleEntry;

/// The bundle's key.
pub const KEY: &str = ulb_bundle_board::KEY;

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &[crate::bundles::work_items::KEY],
        description: "The Kanban board of a space: columns with sub-columns and WIP limits, cards moved by drag \
            and drop (BRD-03, BRD-04)",
    }
}

inventory::submit! {
    crate::registry::search::NotSearchable {
        bundle: KEY,
        reason: "the cards are work items, found through the work items' source",
    }
}

/// A space's board: intranet like the space's work items [D].
impl Classified for Board {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Column names of a team's board: intranet [D].
impl Classified for BoardColumn {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Where a work item stands: intranet like the work item [D].
impl Classified for BoardCard {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Lane names of a team's board: intranet [D].
impl Classified for BoardLane {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Merged cells of a team's board: intranet [D].
impl Classified for BoardCell {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Past definitions of a team's board: intranet [D].
impl Classified for BoardDefinition {
    const CLASS: InformationClass = InformationClass::V2;
}
