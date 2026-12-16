//! Health metrics of a service (#93, SVC-11): only holders of [`HEALTH`] on
//! the unit that looks after the service read them, and the page loads them
//! only when someone asks to show them, so they appear on a shared screen
//! on purpose only. Managers of the unit (or an integration acting for one)
//! record the whole set at once. No register, record, search hit or page
//! prop carries them.

use serde::Serialize;
use serde_json::Value;
use ulb_bundle_service_catalog::health::{self, Direction, Rating, rating};

use super::{MANAGE, ServiceHealth, find, manages};
use crate::org::load_tree;
use crate::roles::PermissionEntry;

/// The key that shows the health metrics of the services a unit looks
/// after; give it to the roles that may see them.
pub const HEALTH: &str = "service_catalog.health";

inventory::submit! {
    PermissionEntry {
        key: HEALTH,
        root_only: false,
        description: "See the health metrics of the services this unit or below looks after (SVC-11).",
    }
}

/// Whether `user_id` holds [`HEALTH`] on `unit`.
pub(super) async fn sees_health(user_id: u64, unit: u64) -> laravel::Result<bool> {
    let tree = load_tree().await?;
    Ok(crate::roles::actor(user_id).await?.holds(&tree, HEALTH, unit))
}

/// One indicator as the page shows it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct IndicatorView {
    pub key: String,
    pub label: String,
    pub value: f64,
    pub unit: String,
    pub target: Option<f64>,
    pub direction: Direction,
    pub rating: Rating,
    pub rating_label: &'static str,
}

/// The health metrics of one service.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct HealthView {
    pub service: u64,
    pub indicators: Vec<IndicatorView>,
    /// When the set was recorded last; none before the first.
    pub recorded_at: Option<i64>,
}

fn views(stored: &Value) -> laravel::Result<Vec<IndicatorView>> {
    let indicators = health::check(stored).map_err(|problem| laravel::abort_with(500, problem))?;
    Ok(indicators
        .into_iter()
        .map(|indicator| {
            let rating = rating(indicator.value, indicator.target, indicator.direction);
            IndicatorView {
                key: indicator.key,
                label: indicator.label,
                value: indicator.value,
                unit: indicator.unit,
                target: indicator.target,
                direction: indicator.direction,
                rating,
                rating_label: rating.label(),
            }
        })
        .collect())
}

async fn view(id: u64) -> laravel::Result<HealthView> {
    let row = ServiceHealth::first_where(ServiceHealth::service_id.eq(id)).await?;
    Ok(HealthView {
        service: id,
        indicators: match &row {
            Some(row) => views(&row.indicators.0)?,
            None => Vec::new(),
        },
        recorded_at: row.map(|row| row.updated_at.as_second()),
    })
}

/// The health metrics of service `id` for `viewer_id`.
///
/// # Errors
///
/// `404` for a service the viewer may not read; `403` without [`HEALTH`]
/// on its unit; a database error.
pub async fn show(viewer_id: u64, id: u64) -> laravel::Result<HealthView> {
    let row = find(viewer_id, id).await?;
    if !sees_health(viewer_id, row.owner_unit_id).await? {
        return Err(laravel::abort_with(403, format!("needs {HEALTH} on the unit")));
    }
    view(id).await
}

/// `editor_id` records the whole set of indicators of service `id`; an
/// indicator left out is gone. One statement, so two recorders at once
/// leave one whole set.
///
/// # Errors
///
/// `404` for a service the editor may not read; `403` without [`MANAGE`]
/// and [`HEALTH`] on its unit (nobody overwrites values they may not see);
/// `422` for a refused set; a database error.
pub async fn record(editor_id: u64, id: u64, input: &Value) -> laravel::Result<HealthView> {
    let row = find(editor_id, id).await?;
    if !(manages(editor_id, row.owner_unit_id).await? && sees_health(editor_id, row.owner_unit_id).await?) {
        return Err(laravel::abort_with(
            403,
            format!("needs {MANAGE} and {HEALTH} on the unit"),
        ));
    }
    let indicators = health::check(input).map_err(|problem| laravel::abort_with(422, problem))?;
    let json = serde_json::to_string(&indicators).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let (service, editor, now) = (id.cast_signed(), editor_id.cast_signed(), laravel::now().timestamp());
    laravel::db::query!(
        "INSERT INTO service_health (service_id, indicators, recorded_by, created_at, updated_at)
         VALUES ({service}, CAST({json} AS jsonb), {editor}, {now}, {now})
         ON CONFLICT (service_id) DO UPDATE
         SET indicators = EXCLUDED.indicators, recorded_by = EXCLUDED.recorded_by, updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    view(id).await
}
