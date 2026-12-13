//! The stored rows of the bundle (#22). Model only: the rules are in
//! `ulb_bundle_work_items`, the information class in `mod.rs`.

use laravel::model::model;
use laravel::time::Timestamp;

/// File `space_file_id` of the team's space is attached to work item
/// `work_item_id`; a file belongs to one work item.
#[model(table = "work_item_files")]
pub struct WorkItemFile {
    pub id: u64,
    pub work_item_id: u64,
    pub space_file_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
