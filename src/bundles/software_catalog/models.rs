//! The stored rows of the bundle `software-catalog` (#336, #337, #338). Model only:
//! the rules are in `ulb_bundle_software_catalog`, the class in `mod.rs`.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::{Map, Value};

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

/// A place entities are read from (#337): a GitLab project's
/// `catalog-info.yaml` or the demo set, its state and what it refused.
#[model(table = "catalog_sources")]
pub struct CatalogSource {
    pub id: u64,
    /// `gitlab:<project id>` or `demo`; the entities' `source`.
    pub source: String,
    pub gitlab_project_id: Option<u64>,
    /// The organisation unit of the team whose project holds the file.
    pub org_unit_id: Option<u64>,
    /// The project's path, such as `ulb/it/web/portal`.
    pub path: String,
    pub web_url: Option<String>,
    /// `read`, `missing`, `broken` or `gone`.
    pub state: String,
    pub blob_id: Option<String>,
    pub problem: Option<String>,
    /// The refused documents, one sentence each.
    pub refused: Json<Vec<String>>,
    /// References another source already held.
    pub conflicts: Json<Vec<String>>,
    pub checked_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The extra information of one entity (#338): the values of the fields of
/// the definition `catalog-entity-meta`, checked by
/// `ulb_bundle_software_catalog::meta`.
#[model(table = "catalog_entity_meta")]
pub struct CatalogEntityMeta {
    pub id: u64,
    /// `kind:namespace/name`, lower case.
    pub entity_ref: String,
    pub field_values: Json<Map<String, Value>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A change of an entity asked for in the platform (#339): it becomes a
/// merge request in the project the entity was read from.
#[model(table = "catalog_changes")]
pub struct CatalogChange {
    pub id: u64,
    /// `kind:namespace/name`, lower case.
    pub entity_ref: String,
    pub gitlab_project_id: u64,
    /// The account that asked.
    pub requested_by: u64,
    /// The edit as the form sent it (field path to value).
    pub edit: Json<Map<String, Value>>,
    pub branch: Option<String>,
    /// `pending` (in the outbox), `opened`, `merged`, `closed` or `failed`.
    pub state: String,
    pub merge_request_iid: Option<u64>,
    pub merge_request_url: Option<String>,
    pub problem: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The file list of a docs folder as GitLab had it (#340): a cache.
#[model(table = "catalog_doc_sites")]
pub struct CatalogDocSite {
    pub id: u64,
    pub gitlab_project_id: u64,
    /// The folder of `mkdocs.yml`, `""` for the top.
    pub dir: String,
    /// `ulb_bundle_software_catalog::docs::Files`.
    pub files: Json<Value>,
    pub read_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A page or picture of a docs folder by blob id (#340): a cache.
#[model(table = "catalog_doc_blobs")]
pub struct CatalogDocBlob {
    pub id: u64,
    pub blob_id: String,
    pub content_base64: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A change of the extra information that waits for a second person
/// because it changes a confidentiality class from or to V3 (CLS-01.7).
#[model(table = "catalog_class_requests")]
pub struct CatalogClassRequest {
    pub id: u64,
    /// `kind:namespace/name`, lower case; one open request per entity.
    pub entity_ref: String,
    /// The checked values that apply on approval.
    pub field_values: Json<Map<String, Value>>,
    pub requested_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
