//! The stored rows of the bundle `strategy-okr` (#98). Models only: the
//! rules are in `ulb_bundle_strategy_okr`, the information classes in
//! `mod.rs`.

use laravel::model::model;
use laravel::time::Timestamp;

/// An objective of one unit for one period.
#[model(table = "okr_objectives")]
pub struct OkrObjective {
    pub id: u64,
    pub org_unit_id: u64,
    pub period: String,
    pub title: String,
    pub description: String,
    pub contributes_to: Option<u64>,
    pub created_by: Option<u64>,
    pub updated_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// How an objective is measured; values in thousandths.
#[model(table = "okr_key_results")]
pub struct OkrKeyResult {
    pub id: u64,
    pub objective_id: u64,
    pub title: String,
    pub unit: String,
    pub baseline_milli: i64,
    pub target_milli: i64,
    pub current_milli: Option<i64>,
    pub created_by: Option<u64>,
    pub updated_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A measure the unit's head derives below an objective.
#[model(table = "okr_measures")]
pub struct OkrMeasure {
    pub id: u64,
    pub objective_id: u64,
    pub title: String,
    pub description: String,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The release of a unit's OKR for a period by the unit above.
#[model(table = "okr_releases")]
pub struct OkrRelease {
    pub id: u64,
    pub org_unit_id: u64,
    pub period: String,
    pub released_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
