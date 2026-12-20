//! The stored rows of the bundle `requirements` (#72). Models only: the
//! rules are in `ulb_bundle_requirements`, the information classes in
//! `mod.rs`.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;
use serde_json::Value;

/// A requirement `REQ-<id>` in a team's space.
#[model(table = "requirements")]
pub struct Requirement {
    pub id: u64,
    pub space_id: u64,
    /// The newest version's title.
    pub title: String,
    pub created_by: u64,
    /// The newest version's number.
    pub current_version: i32,
    /// The version the workflow released last.
    pub released_version: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One version of a requirement; never updated.
#[model(table = "requirement_versions")]
pub struct RequirementVersion {
    pub id: u64,
    pub requirement_id: u64,
    pub number: i32,
    pub title: String,
    /// `ulb_bundle_requirements::Section` list, checked when stored.
    pub sections: Json<Value>,
    pub author_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A space's door for submissions from accounts outside its team (#74).
#[model(table = "requirement_intakes")]
pub struct RequirementIntake {
    pub id: u64,
    pub space_id: u64,
    /// The name submitters see instead of the space's.
    pub name: String,
    pub open: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Who submitted a requirement through which intake (#74).
#[model(table = "requirement_submissions")]
pub struct RequirementSubmission {
    pub id: u64,
    pub requirement_id: u64,
    pub intake_id: u64,
    pub submitted_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A work item linked to a section of a requirement (#73, ANF-02).
#[model(table = "requirement_section_items")]
pub struct RequirementSectionItem {
    pub id: u64,
    pub requirement_id: u64,
    pub section_key: String,
    pub work_item_id: u64,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The stage the stage job last saw for a section (#73, ANF-03).
#[model(table = "requirement_section_stages")]
pub struct RequirementSectionStage {
    pub id: u64,
    pub requirement_id: u64,
    pub section_key: String,
    pub stage: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Feedback sent when a section reached a new stage (#73, ANF-03).
#[model(table = "requirement_feedback")]
pub struct RequirementFeedback {
    pub id: u64,
    pub requirement_id: u64,
    pub section_key: String,
    pub stage: String,
    pub text: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// An account a writer named as a requirement's stakeholder or product
/// owner (#76; STK-02, STK-05).
#[model(table = "requirement_parties")]
pub struct RequirementParty {
    pub id: u64,
    pub requirement_id: u64,
    pub user_id: u64,
    /// `stakeholder` or `product_owner`.
    pub role: String,
    pub named_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
