//! The stored rows of the bundle `bi-platform` (#370). Models only: the
//! rules are in `ulb_bundle_bi_platform`, the information classes in
//! `mod.rs`.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;

/// A dataset of the registry: what BI shows and the services it comes from.
#[model(table = "bi_datasets")]
pub struct BiDataset {
    pub id: u64,
    pub key: String,
    pub title: String,
    pub description: String,
    /// Catalog references of the source services.
    pub sources: Json<Vec<String>>,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
