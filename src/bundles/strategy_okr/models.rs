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
    /// The quarter it is planned for (`2027-Q2`), for the roadmap.
    pub quarter: Option<String>,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A value reached of a key result, with the team's note (STR-08).
#[model(table = "okr_check_ins")]
pub struct OkrCheckIn {
    pub id: u64,
    pub key_result_id: u64,
    pub value_milli: i64,
    pub note: String,
    pub created_by: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A work item of a measure, shown only as a count (STR-09).
#[model(table = "okr_measure_items")]
pub struct OkrMeasureItem {
    pub id: u64,
    pub measure_id: u64,
    pub work_item_id: u64,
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
