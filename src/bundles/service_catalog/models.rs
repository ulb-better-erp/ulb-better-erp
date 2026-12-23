//! The stored rows of the bundle `service-catalog` (#92). Model only: the
//! rules are in `ulb_bundle_service_catalog`, the class in `mod.rs`.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::{Map, Value};

/// One service draft: the values of the core data set and its phase.
#[model(table = "services")]
pub struct Service {
    pub id: u64,
    /// The unit that looks after the service; its kind owns services.
    pub owner_unit_id: u64,
    /// `ulb_bundle_service_catalog::phase::Phase::key`.
    pub phase: String,
    /// `ulb_bundle_service_catalog::phase::Retirement::key`, only in phase
    /// `operate`.
    pub retirement: Option<String>,
    /// `ulb_bundle_service_catalog::phase::Step::key`: the sub-column.
    pub step: String,
    /// The values keyed by the data set's API labels.
    pub field_values: Json<Map<String, Value>>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// An account that wrote a draft: it never approves the draft's decision
/// points (four-eyes rule, #91).
#[model(table = "service_writers")]
pub struct ServiceWriter {
    pub id: u64,
    pub service_id: u64,
    pub user_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The current health metrics of one service (#93): only holders of
/// `service_catalog.health` read them.
#[model(table = "service_health")]
pub struct ServiceHealth {
    pub id: u64,
    pub service_id: u64,
    /// The indicators as `ulb_bundle_service_catalog::health::check` takes them.
    pub indicators: Json<Value>,
    pub recorded_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A person of a draft (SLC-09.1, SLC-09.2): beside the record, never in
/// its fields.
#[model(table = "service_parties")]
pub struct ServiceParty {
    pub id: u64,
    pub service_id: u64,
    pub user_id: u64,
    /// `ulb_bundle_service_catalog::parties::Role::key`.
    pub role: String,
    /// The decision point of an expert; 0 for the others.
    pub point: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The idea intake of a unit (SLC-09.3): open, it takes service ideas.
#[model(table = "service_idea_intakes")]
pub struct ServiceIdeaIntake {
    pub id: u64,
    pub owner_unit_id: u64,
    pub name: String,
    /// Becomes product owner of each idea.
    pub opened_by: u64,
    pub open: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The project of a draft (SLC-09.5): one space, whose board follows it.
#[model(table = "service_projects")]
pub struct ServiceProject {
    pub id: u64,
    pub service_id: u64,
    pub space_id: u64,
    pub linked_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A question the product owner asks about a draft (SLC-09.10).
#[model(table = "service_feedback_requests")]
pub struct ServiceFeedbackRequest {
    pub id: u64,
    pub service_id: u64,
    pub question: String,
    /// `YYYY-MM-DD`, the last day an answer is taken.
    pub due_on: String,
    pub asked_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One person asked, with their answer once given (SLC-09.11).
#[model(table = "service_feedback")]
pub struct ServiceFeedback {
    pub id: u64,
    pub request_id: u64,
    pub user_id: u64,
    pub answer: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
