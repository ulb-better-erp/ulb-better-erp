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

/// A pipeline of the warehouse (#421): its key and the title of its latest
/// version; the file itself is in [`BiPipelineVersion`].
#[model(table = "bi_pipelines")]
pub struct BiPipeline {
    pub id: u64,
    pub key: String,
    pub title: String,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One saved version of a pipeline, append-only (PIPE-10): the canonical
/// file, its spec and the catalog services of its source nodes.
#[model(table = "bi_pipeline_versions")]
pub struct BiPipelineVersion {
    pub id: u64,
    pub pipeline_id: u64,
    pub number: i64,
    pub text: String,
    pub spec: Json<serde_json::Value>,
    pub sources: Json<Vec<String>>,
    pub created_by: u64,
    pub saved_at: Timestamp,
}
