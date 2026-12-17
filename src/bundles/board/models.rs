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
    pub part: String,
    pub state: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
