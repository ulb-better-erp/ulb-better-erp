//! Reports of the metrics (#108; KPI-02, KPI-04, KPI-05): the head of a
//! unit releases the report of its services for a half year or a year;
//! the unit directly above sees the released half years and years, units
//! further up only the released years (`ulb_bundle_metrics_reports::reports`).
//!
//! * **Whose report:** a service belongs to the report of the unit
//!   directly above its owning team (the department of the team; a service
//!   owned by the root belongs to the root's report) [V].
//! * **What is frozen:** at the release the services of the unit the head
//!   sees, with their metrics as of that day (DORA over the last 90 days,
//!   Grafana's last values). Later reads change nothing.
//! * **Who reads:** by the nearest grant of [`REPORTS`] (the role
//!   "Leitung" holds it) on the unit or above it; and per service only who
//!   is cleared for its data class (`data_access::may_view`). Everyone
//!   else gets `404`.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{Value, json};
use ulb_bundle_metrics_reports::reports::{self as rules, Level, Period, ReportError};
use ulb_core::org::{OrgTree, UnitId};
use ulb_core::zone::data_access::{self, Source};
use ulb_core::{Classified, InformationClass};

use super::{KEY, MetricsReport, metrics_of, now_ms, services, visible};
use crate::org::OrgUnit;
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};
use crate::roles::PermissionEntry;

/// The key that reads the reports of a unit (at its level, KPI-04).
pub const REPORTS: &str = "metrics_reports.reports";

/// The key that releases a unit's report, held on the unit itself (KPI-05).
pub const RELEASE: &str = "metrics_reports.release";

inventory::submit! {
    PermissionEntry {
        key: REPORTS,
        root_only: false,
        description: "Read the released metrics reports of a unit and the units below: half years and years for \
            the unit directly below, years further down (KPI-04).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: RELEASE,
        root_only: false,
        description: "Release the metrics report of the unit the role is granted on; a grant above does not \
            count (KPI-05).",
    }
}

/// Metrics of services frozen at the release; their data class is kept
/// per service and checked at every read [D].
impl Classified for MetricsReport {
    const CLASS: InformationClass = InformationClass::V2;
}

inventory::submit! {
    Command {
        bundle: KEY, name: "metrics_reports.reports.index", method: Method::Get,
        path: "/api/service-metrics/reports", status: 200,
        description: "Lists the units whose metrics reports you may read, with the recent periods (half years and \
            years): released (with report_id) or pending (\"noch nicht freigegeben\"). The head of a unit sees \
            every period and may release; the unit directly above sees half years and years; units further up \
            see years only (KPI-04).",
        input_schema: || json!({ "type": "object", "additionalProperties": false }),
        run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "metrics_reports.reports.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "metrics_reports.reports.index", reason: "units, periods and release days, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "metrics_reports.reports.show", method: Method::Get,
        path: "/api/service-metrics/reports/{report_id}", status: 200,
        description: "Shows a released metrics report: the unit, the period, the release day and its services \
            with the metrics as of that day (only services whose data class you are cleared for). 404 if it does \
            not exist or your level does not see it.",
        input_schema: || json!({
            "type": "object",
            "properties": { "report_id": { "type": "integer", "minimum": 1 } },
            "required": ["report_id"],
            "additionalProperties": false,
        }),
        run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "metrics_reports.reports.show", space: SpaceOf::Object(report_space) } }
inventory::submit! {
    ShowsNoPersons {
        command: "metrics_reports.reports.show",
        reason: "metrics of services and the release day, never who released or deployed",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "metrics_reports.reports.store", method: Method::Post,
        path: "/api/service-metrics/reports", status: 201,
        description: "Releases the metrics report of a unit (`unit_id`) for a begun period (`period`: 2027, \
            2027-H1 or 2027-H2): freezes its services' metrics as of today. Only the head of the unit itself \
            (metrics_reports.release granted on that unit); nobody above can force it (403). 409 if the period \
            is released already.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "unit_id": { "type": "integer", "minimum": 1 },
                "period": { "type": "string", "pattern": "^[0-9]{4}(-H[12])?$" },
            },
            "required": ["unit_id", "period"],
            "additionalProperties": false,
        }),
        run: run_store,
    }
}
inventory::submit! { CommandSpace { command: "metrics_reports.reports.store", space: SpaceOf::Object(unit_space) } }

/// The unit whose report a service owned by `owner` belongs to.
fn report_unit(tree: &OrgTree, owner: UnitId) -> UnitId {
    tree.path_to_root(owner).get(1).copied().unwrap_or(owner)
}

fn refused(error: &ReportError) -> laravel::Error {
    let status = match error {
        ReportError::NotHead => 403,
        ReportError::Period | ReportError::Future => 422,
    };
    laravel::abort_with(status, error.to_string())
}

/// Today as (year, month), in the application's time.
fn today() -> (u16, u8) {
    let now = laravel::now();
    (
        u16::try_from(now.year()).unwrap_or_default(),
        u8::try_from(now.month()).unwrap_or(1),
    )
}

fn day_of(timestamp: laravel::time::Timestamp) -> String {
    timestamp.strftime("%Y-%m-%d").to_string()
}

/// One period of a unit as listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PeriodView {
    pub period: String,
    pub label: String,
    /// `released` or `pending`.
    pub state: &'static str,
    pub report_id: Option<u64>,
    pub released_on: Option<String>,
    pub may_release: bool,
}

/// A unit whose reports the viewer reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitReports {
    pub id: u64,
    pub name: String,
    /// `head`, `above` or `top`.
    pub level: &'static str,
    pub periods: Vec<PeriodView>,
}

const fn level_name(level: Level) -> &'static str {
    match level {
        Level::Head => "head",
        Level::Above => "above",
        Level::Top => "top",
    }
}

/// The units whose reports `user_id` reads, with the recent periods.
///
/// # Errors
///
/// A database error.
pub async fn index(user_id: u64) -> laravel::Result<Vec<UnitReports>> {
    let actor = crate::roles::actor(user_id).await?;
    let tree = crate::org::load_tree().await?;
    // A unit flagged "möglicherweise V4" (or below one) is not listed (#600).
    let hidden = crate::org::hidden_by_flag(user_id).await?;
    let mut units: Vec<UnitId> = services()
        .await?
        .iter()
        .map(|service| report_unit(&tree, service.owner))
        .filter(|unit| !hidden.contains(unit))
        .collect();
    units.sort_unstable();
    units.dedup();
    let names: BTreeMap<u64, String> = OrgUnit::all()
        .await?
        .into_iter()
        .map(|unit| (unit.id, unit.name))
        .collect();
    let (year, month) = today();
    let recent = Period::recent(year, month);
    let mut listed = Vec::new();
    for unit in units {
        let Some(level) = Level::of(&tree, &actor, REPORTS, unit) else {
            continue;
        };
        let released: BTreeMap<String, MetricsReport> = MetricsReport::query()
            .filter(MetricsReport::org_unit_id.eq(unit))
            .get()
            .await?
            .into_iter()
            .map(|report| (report.period.clone(), report))
            .collect();
        let may_release = rules::may_release(&tree, &actor, RELEASE, unit);
        let periods: Vec<PeriodView> = recent
            .iter()
            .filter_map(|period| {
                let report = released.get(&period.to_string());
                let shown = match report {
                    Some(_) => level.sees(*period, true),
                    None => level.sees_pending(*period),
                };
                shown.then(|| PeriodView {
                    period: period.to_string(),
                    label: period.label(),
                    state: if report.is_some() { "released" } else { "pending" },
                    report_id: report.map(|report| report.id),
                    released_on: report.map(|report| day_of(report.created_at)),
                    may_release: report.is_none() && may_release,
                })
            })
            .collect();
        listed.push(UnitReports {
            id: unit,
            name: names.get(&unit).cloned().unwrap_or_default(),
            level: level_name(level),
            periods,
        });
    }
    Ok(listed)
}

/// A report as read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReportView {
    pub id: u64,
    pub unit: String,
    pub period: String,
    pub label: String,
    pub released_on: String,
    /// The services the reader is cleared for, as frozen at the release.
    pub services: Vec<Value>,
}

/// The report `id` if `user_id`'s level sees it, else `404` alike.
async fn readable(user_id: u64, id: u64) -> laravel::Result<(MetricsReport, Period)> {
    let report = MetricsReport::find(id).await?.ok_or_else(|| laravel::abort(404))?;
    let period = Period::parse(&report.period).map_err(|_| laravel::abort(404))?;
    laravel::abort_if(unit_hidden(user_id, report.org_unit_id).await?, 404)?;
    let actor = crate::roles::actor(user_id).await?;
    let tree = crate::org::load_tree().await?;
    let level = Level::of(&tree, &actor, REPORTS, report.org_unit_id).ok_or_else(|| laravel::abort(404))?;
    laravel::abort_unless(level.sees(period, true), 404)?;
    Ok((report, period))
}

/// The report `id` as `user_id` reads it.
///
/// # Errors
///
/// `404`, or a database error.
pub async fn show(user_id: u64, id: u64) -> laravel::Result<ReportView> {
    let (report, period) = readable(user_id, id).await?;
    let actor = crate::roles::actor(user_id).await?;
    let tree = crate::org::load_tree().await?;
    let hidden = crate::org::hidden_by_flag(user_id).await?;
    let cleared = |service: &Value| {
        let owner = service["owner"].as_u64().unwrap_or_default();
        if hidden.contains(&owner) {
            return false;
        }
        let class = service["class"]
            .as_str()
            .and_then(|class| class.parse::<InformationClass>().ok())
            .unwrap_or(InformationClass::V4);
        data_access::may_view(&actor, &tree, crate::zones::ZONE, &[Source { class, owner }])
    };
    let services = report.services.0.as_array().cloned().unwrap_or_default();
    Ok(ReportView {
        id: report.id,
        unit: OrgUnit::find(report.org_unit_id)
            .await?
            .map(|unit| unit.name)
            .unwrap_or_default(),
        period: period.to_string(),
        label: period.label(),
        released_on: day_of(report.created_at),
        services: services.into_iter().filter(cleared).collect(),
    })
}

/// Releases the report of `unit` for `period`, frozen now.
///
/// # Errors
///
/// `404` for a unit without a level, the rule's refusal, `409` if
/// released already, or a database error.
pub async fn release(user_id: u64, unit: UnitId, period: &str) -> laravel::Result<ReportView> {
    let period = Period::parse(period).map_err(|error| refused(&error))?;
    let actor = crate::roles::actor(user_id).await?;
    let tree = crate::org::load_tree().await?;
    laravel::abort_if(unit_hidden(user_id, unit).await?, 404)?;
    laravel::abort_unless(Level::of(&tree, &actor, REPORTS, unit).is_some(), 404)?;
    rules::check_release(&tree, &actor, RELEASE, unit, period, today()).map_err(|error| refused(&error))?;
    let frozen = freeze(&tree, unit, |service| visible(&actor, &tree, service)).await?;
    let key = period.to_string();
    let stored = crate::org::locked(async || {
        let taken = MetricsReport::query()
            .filter(MetricsReport::org_unit_id.eq(unit))
            .filter(MetricsReport::period.eq(key.as_str()))
            .first()
            .await?;
        laravel::abort_if(taken.is_some(), 409)?;
        store(unit, &key, frozen.clone(), Some(user_id)).await
    })
    .await?;
    show(user_id, stored.id).await
}

/// The services of the report of `unit` that `shown` admits, with their
/// metrics as of now.
///
/// # Errors
///
/// A database error.
pub async fn freeze(
    tree: &OrgTree,
    unit: UnitId,
    shown: impl Fn(&super::Service) -> bool,
) -> laravel::Result<Vec<Value>> {
    let now = now_ms();
    let mut frozen = Vec::new();
    for service in services().await? {
        if report_unit(tree, service.owner) != unit || !shown(&service) {
            continue;
        }
        let read = metrics_of(&service, now).await?;
        frozen.push(json!({
            "namespace": service.namespace,
            "name": service.name,
            "title": service.title,
            "team": read.service.team,
            "owner": service.owner,
            "class": service.class.to_string(),
            "dora": read.dora,
            "health": read.health,
        }));
    }
    Ok(frozen)
}

/// Stores a released report.
///
/// # Errors
///
/// A database error.
pub async fn store(
    unit: UnitId,
    period: &str,
    services: Vec<Value>,
    by: Option<u64>,
) -> laravel::Result<MetricsReport> {
    laravel::model::create!(MetricsReport {
        org_unit_id: unit,
        period: period.to_owned(),
        services: laravel::db::Json(Value::Array(services)),
        released_by: by,
    })
    .await
}

fn id_of(call: &Call, name: &str) -> laravel::Result<u64> {
    call.input
        .get(name)
        .and_then(Value::as_u64)
        .ok_or_else(|| laravel::abort(404))
}

pub(super) fn report_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        readable(call.user.id, id_of(call, "report_id")?).await?;
        Ok(None)
    })
}

/// Whether `unit` is hidden from `user_id` by a flag (#600): it then
/// answers `404` like a unit without a level.
async fn unit_hidden(user_id: u64, unit: UnitId) -> laravel::Result<bool> {
    Ok(crate::org::hidden_by_flag(user_id).await?.contains(&unit))
}

fn unit_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        laravel::abort_if(unit_hidden(call.user.id, id_of(call, "unit_id")?).await?, 404)?;
        let actor = crate::roles::actor(call.user.id).await?;
        let tree = crate::org::load_tree().await?;
        laravel::abort_unless(
            Level::of(&tree, &actor, REPORTS, id_of(call, "unit_id")?).is_some(),
            404,
        )?;
        Ok(None)
    })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(json!({ "units": index(call.user.id).await? })) })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(show(call.user.id, id_of(&call, "report_id")?).await?) })
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let period = super::commands::text_of(&call.input, "period").ok_or_else(|| refused(&ReportError::Period))?;
        to_json(release(call.user.id, id_of(&call, "unit_id")?, &period).await?)
    })
}
