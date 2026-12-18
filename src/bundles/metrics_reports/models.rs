//! The stored rows of the bundle `metrics-reports` (#107). Models only: the
//! rules are in `ulb_bundle_metrics_reports`, the information classes in
//! `mod.rs`.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;

/// A GitLab project whose deliveries are read, and where its next read
/// starts.
#[model(table = "metrics_projects")]
pub struct MetricsProject {
    pub id: u64,
    pub gitlab_project_id: u64,
    pub path: String,
    pub deployed_after_ms: Option<i64>,
    pub changed_after_ms: Option<i64>,
    pub read_at: Option<Timestamp>,
    pub problem: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A successful deployment to production.
#[model(table = "metrics_deployments")]
pub struct MetricsDeployment {
    pub id: u64,
    pub gitlab_project_id: u64,
    pub deployment_id: u64,
    pub environment: String,
    pub finished_ms: i64,
    /// Merge times of the merge requests it shipped, in milliseconds.
    pub merged_ms: Json<Vec<i64>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// An incident of a project.
#[model(table = "metrics_incidents")]
pub struct MetricsIncident {
    pub id: u64,
    pub gitlab_project_id: u64,
    pub incident_id: u64,
    pub opened_ms: i64,
    pub closed_ms: Option<i64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// What Grafana said last about a service (KPI-03).
#[model(table = "metrics_service_health")]
pub struct MetricsServiceHealth {
    pub id: u64,
    pub entity_ref: String,
    pub availability_permille: Option<i64>,
    pub response_ms: Option<i64>,
    pub read_at: Option<Timestamp>,
    pub problem: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The released report of a unit for a half year or a year (#108): its
/// services with their metrics as of the release day.
#[model(table = "metrics_reports")]
pub struct MetricsReport {
    pub id: u64,
    pub org_unit_id: u64,
    pub period: String,
    pub services: Json<serde_json::Value>,
    pub released_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
