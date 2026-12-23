//! The stored rows of the bundle (#26). Model only: the rules are in
//! `ulb_bundle_board`, the information classes in `board.rs`.

use laravel::model::model;
use laravel::time::Timestamp;

/// The board of space `space_id`; one per space, made on first use.
#[model(table = "boards")]
pub struct Board {
    pub id: u64,
    pub space_id: u64,
    pub version: i64,
    /// The definition as JSON (#219): column axis and filter; `None` free columns.
    pub definition: Option<String>,
    /// Raised with every new definition.
    pub definition_version: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A column of board `board_id`, in `position` order.
#[model(table = "board_columns")]
pub struct BoardColumn {
    pub id: u64,
    pub board_id: u64,
    pub position: i32,
    pub name: String,
    pub wip_limit: Option<i32>,
    pub split: bool,
    pub done: bool,
    /// A column derived from field values (#219): the JSON array of its keys.
    pub value_key: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Where work item `work_item_id` stands: column, part, and the GitLab
/// state the move asked for. A work item without a row stands where its
/// state puts it.
#[model(table = "board_cards")]
pub struct BoardCard {
    pub id: u64,
    pub work_item_id: u64,
    pub column_id: u64,
    pub lane_id: Option<u64>,
    pub part: String,
    pub state: String,
    /// The place in a queue lane, 1 first (#28); `None` unranked.
    pub rank: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A lane (row) of board `board_id`, in `position` order (#27).
#[model(table = "board_lanes")]
pub struct BoardLane {
    pub id: u64,
    pub board_id: u64,
    pub position: i32,
    pub name: String,
    /// A priority queue: its cards are ordered by rank (#28, BRD-02).
    pub queue: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A merged cell of board `board_id` (#27, BRD-01): the rectangle between
/// two lanes and two columns, with a WIP limit of its own.
#[model(table = "board_cells")]
pub struct BoardCell {
    pub id: u64,
    pub board_id: u64,
    pub name: String,
    pub lane_from_id: u64,
    pub lane_to_id: u64,
    pub column_from_id: u64,
    pub column_to_id: u64,
    pub wip_limit: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Version `version` of the definition of board `board_id`, as it was set
/// by `user_id` (#219).
#[model(table = "board_definitions")]
pub struct BoardDefinition {
    pub id: u64,
    pub board_id: u64,
    pub version: i32,
    pub definition: String,
    pub user_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
