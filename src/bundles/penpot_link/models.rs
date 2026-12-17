//! The stored rows of the bundle `penpot-link` (#79). Models only: the
//! rules are in `ulb_bundle_penpot_link`, the information class in
//! `mod.rs`.

use laravel::model::model;
use laravel::time::Timestamp;

/// A link from a requirement to a Penpot design.
#[model(table = "penpot_links")]
pub struct PenpotLink {
    pub id: u64,
    pub requirement_id: u64,
    pub url: String,
    /// Penpot's file ID, lower case.
    pub file_id: String,
    pub title: String,
    /// An image of the requirement's space shown as the design's preview.
    pub preview_file_id: Option<u64>,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
