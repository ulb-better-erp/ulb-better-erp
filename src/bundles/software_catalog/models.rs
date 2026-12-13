//! The stored rows of the bundle `software-catalog` (#336). Model only:
//! the rules are in `ulb_bundle_software_catalog`, the class in `mod.rs`.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::Value;

/// One Backstage entity as its file holds it.
#[model(table = "catalog_entities")]
pub struct CatalogEntity {
    pub id: u64,
    /// `kind:namespace/name`, lower case.
    pub entity_ref: String,
    pub kind: String,
    pub document: Json<Value>,
    /// Where it was read: `demo`, later a GitLab project and path (#337).
    pub source: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
