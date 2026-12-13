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

/// A link between two work items (#23): `blocks` from the blocking to the
/// blocked item, `relates` from the smaller to the larger number
/// (`ulb_bundle_work_items::links`).
#[model(table = "work_item_links")]
pub struct WorkItemLink {
    pub id: u64,
    pub from_item_id: u64,
    pub to_item_id: u64,
    pub kind: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One entry of the checklist of artifact `<prefix>-<number>` (#23).
#[model(table = "checklist_entries")]
pub struct ChecklistEntry {
    pub id: u64,
    pub artifact_prefix: String,
    pub artifact_number: u64,
    pub position: i32,
    pub text: String,
    pub done: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
