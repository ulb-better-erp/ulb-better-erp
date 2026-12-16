//! The stored rows of the bundle `sla-workflows` (#47). Model only: the
//! rules are in `ulb_bundle_sla_workflows`, the class in `mod.rs`.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::Value;

/// One category of the central catalog.
#[model(table = "sla_categories")]
pub struct SlaCategory {
    pub id: u64,
    pub name: String,
    /// The workflow its tickets run on; none for the one bound to tickets.
    pub workflow_id: Option<u64>,
    /// `ulb_bundle_sla_workflows::sla::Sla` as JSON.
    pub sla: Json<Value>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
