//! The stored rows of the bundle `approvals` (#44). Models only: the rules
//! are in `ulb_bundle_approvals`, the information classes in `mod.rs`.

use laravel::model::model;
use laravel::time::Timestamp;

/// An approval rule: holders of a role approve documents of a type and/or
/// in a space.
#[model(table = "approval_rules")]
pub struct ApprovalRule {
    pub id: u64,
    pub role_id: u64,
    pub artifact_type: Option<String>,
    pub space_id: Option<u64>,
    /// `do`, `approve`, `consult` or `inform` (#45).
    pub part: String,
    pub created_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One approval of one document under one rule.
#[model(table = "approvals")]
pub struct Approval {
    pub id: u64,
    pub artifact: String,
    pub approval_rule_id: u64,
    pub approver_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The method of an artifact type (#45): `raci` or `daci`; a type without
/// a row uses RACI.
#[model(table = "approval_methods")]
pub struct ApprovalMethod {
    pub id: u64,
    pub artifact_type: String,
    pub method: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
