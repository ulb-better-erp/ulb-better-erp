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
    /// The file in the Git repository the pipeline is imported from (#424);
    /// set means Git-linked.
    pub git_path: Option<String>,
    /// The newest Git commit processed for the pipeline, also when it added
    /// no version (#424 review 4, F1).
    pub git_seen: Option<String>,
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
    /// The commit the version was imported at, for a Git import (#424).
    pub git_commit: Option<String>,
    pub created_by: u64,
    pub saved_at: Timestamp,
}

/// A dashboard in a space; its title follows the latest version (#413).
#[model(table = "bi_dashboards")]
pub struct BiDashboard {
    pub id: u64,
    pub space_id: u64,
    pub title: String,
    pub created_by: u64,
    /// The file of a certified dashboard (#417), `<space>/<name>.json`.
    pub certified_path: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A saved version of a dashboard: never changed (append-only).
#[model(table = "bi_dashboard_versions")]
pub struct BiDashboardVersion {
    pub id: u64,
    pub dashboard_id: u64,
    pub number: i32,
    pub spec: Json<serde_json::Value>,
    pub author_id: u64,
    /// `builder`, `chat`, `file` or `restore`.
    pub origin: String,
    pub created_at: Timestamp,
}

/// An LLM provider the admin configured (#415); the key stays in its file.
#[model(table = "bi_llm_providers")]
pub struct BiLlmProvider {
    pub id: u64,
    pub name: String,
    pub base_url: String,
    pub models: Json<Vec<String>>,
    pub default_model: String,
    pub key_file: String,
    pub daily_tokens_per_person: i64,
    pub monthly_tokens: i64,
    pub is_default: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
