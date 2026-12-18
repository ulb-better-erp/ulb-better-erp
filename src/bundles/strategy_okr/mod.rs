//! Bundle `strategy-okr` (#97, first slice #98; STR-01, STR-03 to STR-06):
//! strategy, objectives and key results per organisation unit, measures
//! below them and the release by the unit above
//! (`okf/architecture/strategy-okr.md`).
//!
//! * **Who sees:** whoever sees a unit in the organisation chart sees its
//!   objectives (`OrgTree::can_see`, ORG-01), released or not, with the
//!   release state; units hidden by a V4 flag stay hidden. No person is
//!   named: the OKR of a unit are the unit's, not someone's.
//! * **Who writes:** a holder of [`WRITE`] on the unit (the role "Leitung"
//!   of the unit and of every unit above holds it), for objectives, key
//!   results and measures alike (STR-03, STR-04).
//! * **Release (STR-06):** a holder of [`RELEASE`] on the unit directly
//!   above, who wrote nothing of the set; any later change of the plan
//!   (not a check-in of a current value) takes the release back.

mod artifact;
mod commands;
mod demo;
mod models;
mod page;
mod report;

use std::collections::{BTreeMap, BTreeSet};

use laravel::db;
use serde::Serialize;
use ulb_bundle_strategy_okr::{self as rules, OkrError, Period};
use ulb_core::org::roles::Actor;
use ulb_core::org::{OrgTree, UnitId};
use ulb_core::{Classified, InformationClass};

pub use models::{OkrCheckIn, OkrKeyResult, OkrMeasure, OkrMeasureItem, OkrObjective, OkrRelease};

use crate::org::{OrgUnit, OrgUnitKind};
use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;

/// The bundle's key.
pub const KEY: &str = rules::KEY;

/// The key that writes a unit's objectives, key results and measures.
pub const WRITE: &str = "strategy_okr.write";

/// The key that releases the OKR of the units below.
pub const RELEASE: &str = "strategy_okr.release";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["work-items", "approvals"],
        description: "Strategy and OKR per organisation unit: objectives, key results, measures and the release by \
            the unit above (STR-01, STR-03 to STR-06).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: WRITE,
        root_only: false,
        description: "Write the objectives, key results and measures of a unit (and of the units below it).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: RELEASE,
        root_only: false,
        description: "Release the OKR of the units directly below a unit (STR-06).",
    }
}

inventory::submit! {
    crate::registry::search::NotSearchable {
        bundle: KEY,
        reason: "objectives are read per unit and period on one page and found by their OKR-<id> badges",
    }
}

/// Plans of the units, no person [D].
impl Classified for OkrObjective {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Numbers of a plan, no person [D].
impl Classified for OkrKeyResult {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Measures of a plan, no person [D].
impl Classified for OkrMeasure {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A value reached with the team's note; the writer is kept for the
/// record but never shown [D].
impl Classified for OkrCheckIn {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Which work items serve a measure [D].
impl Classified for OkrMeasureItem {
    const CLASS: InformationClass = InformationClass::V2;
}

/// That and when a plan was released [D].
impl Classified for OkrRelease {
    const CLASS: InformationClass = InformationClass::V2;
}

/// `OKR-<id>`.
#[must_use]
pub fn reference(id: u64) -> String {
    format!("{}-{id}", rules::PREFIX)
}

/// The refusal of a rule, `422` unless it is about who may.
pub fn refused(error: &OkrError) -> laravel::Error {
    let status = match error {
        OkrError::NotAbove | OkrError::Writer => 403,
        _ => 422,
    };
    laravel::abort_with(status, error.to_string())
}

/// The viewer's actor, the tree and the units hidden from them.
pub struct Sight {
    /// The viewer.
    pub user_id: u64,
    pub actor: Actor,
    pub tree: OrgTree,
    pub hidden: BTreeSet<u64>,
}

impl Sight {
    /// What `user_id` sees now.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn of(user_id: u64) -> laravel::Result<Self> {
        Ok(Self {
            user_id,
            actor: crate::roles::actor(user_id).await?,
            tree: crate::org::load_tree().await?,
            hidden: crate::org::hidden_by_flag(user_id).await?,
        })
    }

    /// Whether the viewer sees `unit` (and so its OKR).
    #[must_use]
    pub fn sees(&self, unit: UnitId) -> bool {
        !self.hidden.contains(&unit) && self.tree.can_see(&self.actor.units, unit)
    }

    /// Whether the viewer writes the OKR of `unit`.
    #[must_use]
    pub fn writes(&self, unit: UnitId) -> bool {
        self.sees(unit) && self.actor.holds(&self.tree, WRITE, unit)
    }

    /// `404` for a unit the viewer does not see, `403` without [`WRITE`].
    ///
    /// # Errors
    ///
    /// The refusal.
    pub fn require_write(&self, unit: UnitId) -> laravel::Result<()> {
        laravel::abort_unless(self.sees(unit), 404)?;
        laravel::abort_unless(self.writes(unit), 403)
    }

    /// Whether the viewer checks in for `unit` (STR-08): a member of the
    /// unit or a writer of its OKR.
    #[must_use]
    pub fn checks_in(&self, unit: UnitId) -> bool {
        self.sees(unit) && rules::report::may_check_in(&self.tree, &self.actor, WRITE, unit)
    }
}

/// The objective `id` if the viewer sees its unit, else `404` alike for a
/// missing and a hidden one.
///
/// # Errors
///
/// `404`, or a database error.
pub async fn visible_objective(sight: &Sight, id: u64) -> laravel::Result<OkrObjective> {
    let objective = OkrObjective::find(id)
        .await?
        .filter(|objective| sight.sees(objective.org_unit_id))
        .ok_or_else(|| laravel::abort(404))?;
    // A flagged objective is as unreachable as an unknown one (#591).
    crate::v4_flags::ensure_visible(sight.user_id, rules::PREFIX, objective.id).await?;
    Ok(objective)
}

/// The period of a stored objective (`422` cannot happen for stored rows).
fn period_of(objective: &OkrObjective) -> laravel::Result<Period> {
    Period::parse(&objective.period).map_err(|error| refused(&error))
}

/// Takes back the release of `unit` for `period` after a change of its
/// plan. Runs inside the change's transaction.
///
/// # Errors
///
/// A database error.
pub async fn take_back_release(unit: u64, period: &str) -> laravel::Result<()> {
    let unit = unit.cast_signed();
    db::query!("DELETE FROM okr_releases WHERE org_unit_id = {unit} AND period = {period}")
        .statement()
        .await?;
    Ok(())
}

/// Requires that `contributes_to` names an objective the viewer sees, of a
/// unit above `unit`, in a period containing `period`.
///
/// # Errors
///
/// `422` for any other objective, unknown and hidden alike.
pub async fn check_contribution(
    sight: &Sight,
    unit: UnitId,
    period: Period,
    contributes_to: u64,
) -> laravel::Result<()> {
    let target = visible_objective(sight, contributes_to)
        .await
        .map_err(|_| refused(&OkrError::Contribution))?;
    rules::may_contribute(&sight.tree, unit, period, target.org_unit_id, period_of(&target)?)
        .map_err(|error| refused(&error))
}

/// A key result as read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KeyResultView {
    pub id: u64,
    pub title: String,
    pub unit: String,
    pub baseline: f64,
    pub target: f64,
    pub current: Option<f64>,
    /// Whole percent from the baseline to the target.
    pub progress: u8,
    /// The day of the latest check-in, `YYYY-MM-DD`.
    pub last_on: Option<String>,
    /// The change since the check-in before the latest.
    pub change: Option<f64>,
    /// No check-in within the last 14 days (STR-08).
    pub stale: bool,
    /// The team's note of the latest check-in.
    pub note: String,
    /// How many check-ins there are.
    pub check_ins: usize,
}

/// The work items of a measure, as numbers only (STR-09).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ItemCounts {
    pub total: usize,
    pub open: usize,
    pub done: usize,
}

/// A measure as read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MeasureView {
    pub id: u64,
    pub title: String,
    pub description: String,
    /// The quarter it is planned for (`2027-Q2`), for the roadmap.
    pub quarter: Option<String>,
    pub items: ItemCounts,
}

/// The objective another one contributes to, if the viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TargetView {
    pub id: u64,
    pub reference: String,
    pub title: String,
}

/// An objective as read.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ObjectiveView {
    pub id: u64,
    pub reference: String,
    pub title: String,
    pub description: String,
    pub contributes_to: Option<TargetView>,
    pub key_results: Vec<KeyResultView>,
    pub measures: Vec<MeasureView>,
    /// The mean progress of its key results.
    pub progress: u8,
}

/// The release state of a unit's OKR for the period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReleaseView {
    /// `strategy` (the root: none needed), `pending` or `released`.
    pub state: &'static str,
    /// When it was released, `YYYY-MM-DD`.
    pub released_on: Option<String>,
    /// Whether the viewer may release it now (the unit above, no writer).
    pub may_release: bool,
}

/// One unit with its OKR for the period.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnitView {
    pub id: u64,
    pub name: String,
    pub kind: String,
    /// How deep below the root, for indenting.
    pub depth: usize,
    pub may_write: bool,
    /// Whether the viewer checks in for the unit (its team, STR-08).
    pub may_check_in: bool,
    pub release: ReleaseView,
    pub objectives: Vec<ObjectiveView>,
}

/// The OKR of every unit the viewer sees, for one period.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Overview {
    pub period: String,
    pub label: String,
    /// The quarters of the period, the columns of the roadmap.
    pub quarters: Vec<QuarterView>,
    /// Units with objectives, and units the viewer may write, in the order
    /// of the organisation chart.
    pub units: Vec<UnitView>,
}

/// A quarter of the period.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuarterView {
    pub key: String,
    pub label: String,
}

/// Who wrote anything of the OKR of `unit` for `period`.
async fn writers(objectives: &[OkrObjective]) -> laravel::Result<BTreeSet<u64>> {
    let ids: Vec<u64> = objectives.iter().map(|objective| objective.id).collect();
    let mut writers: BTreeSet<u64> = objectives
        .iter()
        .flat_map(|objective| [objective.created_by, objective.updated_by])
        .flatten()
        .collect();
    for result in OkrKeyResult::query()
        .filter(OkrKeyResult::objective_id.is_in(&ids))
        .get()
        .await?
    {
        writers.extend([result.created_by, result.updated_by].into_iter().flatten());
    }
    for measure in OkrMeasure::query()
        .filter(OkrMeasure::objective_id.is_in(&ids))
        .get()
        .await?
    {
        writers.extend(measure.created_by);
    }
    Ok(writers)
}

/// The objectives of `unit` for `period`, oldest first.
///
/// # Errors
///
/// A database error.
pub async fn objectives_of(unit: u64, period: &str) -> laravel::Result<Vec<OkrObjective>> {
    OkrObjective::query()
        .filter(OkrObjective::org_unit_id.eq(unit))
        .filter(OkrObjective::period.eq(period))
        .order_by(OkrObjective::id)
        .get()
        .await
}

/// Checks that `user_id` may release the OKR of `unit` for `period`.
///
/// # Errors
///
/// `422` without objectives, the rule's refusal, or a database error.
pub async fn check_release(sight: &Sight, user_id: u64, unit: UnitId, period: &str) -> laravel::Result<()> {
    let objectives = objectives_of(unit, period).await?;
    if objectives.is_empty() {
        return Err(laravel::abort_with(422, "Ohne Ziele gibt es nichts freizugeben."));
    }
    rules::check_release(
        &sight.tree,
        &sight.actor,
        RELEASE,
        unit,
        user_id,
        &writers(&objectives).await?,
    )
    .map_err(|error| refused(&error))
}

fn day_of(timestamp: laravel::time::Timestamp) -> String {
    timestamp.strftime("%Y-%m-%d").to_string()
}

/// Reads the OKR of every unit `user_id` sees for `period`.
///
/// # Errors
///
/// `422` for a period that is none, or a database error.
pub async fn overview(user_id: u64, period: &str) -> laravel::Result<Overview> {
    let period = Period::parse(period).map_err(|error| refused(&error))?;
    let key = period.to_string();
    let sight = Sight::of(user_id).await?;
    let units = OrgUnit::all().await?;
    let kinds: BTreeMap<u64, String> = OrgUnitKind::all()
        .await?
        .into_iter()
        .map(|kind| (kind.id, kind.label))
        .collect();
    let all = OkrObjective::query()
        .filter(OkrObjective::period.eq(key.as_str()))
        .get()
        .await?;
    let all = crate::v4_flags::retain_visible(user_id, rules::PREFIX, all, |objective| objective.id).await?;
    let mut by_unit: BTreeMap<u64, Vec<OkrObjective>> = BTreeMap::new();
    for objective in all {
        by_unit.entry(objective.org_unit_id).or_default().push(objective);
    }
    let releases: BTreeMap<u64, OkrRelease> = OkrRelease::query()
        .filter(OkrRelease::period.eq(key.as_str()))
        .get()
        .await?
        .into_iter()
        .map(|release| (release.org_unit_id, release))
        .collect();
    let mut views = Vec::new();
    for unit in order(&units) {
        if !sight.sees(unit.id) {
            continue;
        }
        let mut objectives = by_unit.remove(&unit.id).unwrap_or_default();
        objectives.sort_by_key(|objective| objective.id);
        let may_write = sight.writes(unit.id);
        if objectives.is_empty() && !may_write {
            continue;
        }
        let release = match (rules::approver_unit(&sight.tree, unit.id), releases.get(&unit.id)) {
            (None, _) => ReleaseView {
                state: "strategy",
                released_on: None,
                may_release: false,
            },
            (Some(_), Some(release)) => ReleaseView {
                state: "released",
                released_on: Some(day_of(release.created_at)),
                may_release: false,
            },
            (Some(_), None) => ReleaseView {
                state: "pending",
                released_on: None,
                may_release: !objectives.is_empty()
                    && rules::check_release(
                        &sight.tree,
                        &sight.actor,
                        RELEASE,
                        unit.id,
                        user_id,
                        &writers(&objectives).await?,
                    )
                    .is_ok(),
            },
        };
        let mut read = Vec::with_capacity(objectives.len());
        for objective in objectives {
            read.push(objective_view(&sight, objective).await?);
        }
        views.push(UnitView {
            id: unit.id,
            name: unit.name.clone(),
            kind: kinds.get(&unit.kind_id).cloned().unwrap_or_default(),
            depth: sight.tree.path_to_root(unit.id).len().saturating_sub(1),
            may_write,
            may_check_in: sight.checks_in(unit.id),
            release,
            objectives: read,
        });
    }
    Ok(Overview {
        period: key,
        label: period.label(),
        quarters: rules::report::quarters(period)
            .into_iter()
            .map(|quarter| QuarterView {
                key: quarter.to_string(),
                label: quarter.label(),
            })
            .collect(),
        units: views,
    })
}

/// Units depth first from the root, siblings by name.
fn order(units: &[OrgUnit]) -> Vec<&OrgUnit> {
    let mut children: BTreeMap<Option<u64>, Vec<&OrgUnit>> = BTreeMap::new();
    for unit in units {
        children.entry(unit.parent_id).or_default().push(unit);
    }
    for list in children.values_mut() {
        list.sort_by(|a, b| (&a.name, a.id).cmp(&(&b.name, b.id)));
    }
    let mut ordered = Vec::with_capacity(units.len());
    let mut stack: Vec<&OrgUnit> = children.get(&None).cloned().unwrap_or_default();
    stack.reverse();
    while let Some(unit) = stack.pop() {
        // A damaged chart cannot loop: every unit is taken once.
        if ordered.iter().any(|seen: &&OrgUnit| seen.id == unit.id) {
            continue;
        }
        ordered.push(unit);
        if let Some(below) = children.get(&Some(unit.id)) {
            stack.extend(below.iter().rev());
        }
    }
    ordered
}

/// One objective as `sight` reads it.
///
/// # Errors
///
/// A database error.
pub async fn objective_view(sight: &Sight, objective: OkrObjective) -> laravel::Result<ObjectiveView> {
    let results = OkrKeyResult::query()
        .filter(OkrKeyResult::objective_id.eq(objective.id))
        .order_by(OkrKeyResult::id)
        .get()
        .await?;
    let mut check_ins = report::check_ins_of(&results).await?;
    let now = laravel::now().timestamp().as_second();
    let key_results: Vec<KeyResultView> = results
        .into_iter()
        .map(|result| {
            let (baseline, target) = (
                rules::from_milli(result.baseline_milli),
                rules::from_milli(result.target_milli),
            );
            let current = result.current_milli.map(rules::from_milli);
            let history = check_ins.remove(&result.id).unwrap_or_default();
            let points: Vec<(f64, i64)> = history
                .iter()
                .map(|check_in| (rules::from_milli(check_in.value_milli), check_in.created_at.as_second()))
                .collect();
            let trend = rules::report::trend(&points, now);
            let latest = history.last();
            KeyResultView {
                id: result.id,
                progress: rules::progress(baseline, target, current),
                title: result.title,
                unit: result.unit,
                baseline,
                target,
                current,
                last_on: latest.map(|check_in| day_of(check_in.created_at)),
                change: trend.change,
                stale: trend.stale,
                note: latest.map(|check_in| check_in.note.clone()).unwrap_or_default(),
                check_ins: history.len(),
            }
        })
        .collect();
    let stored = OkrMeasure::query()
        .filter(OkrMeasure::objective_id.eq(objective.id))
        .order_by(OkrMeasure::id)
        .get()
        .await?;
    let mut counts = report::item_counts(&stored).await?;
    let measures = stored
        .into_iter()
        .map(|measure| MeasureView {
            items: counts.remove(&measure.id).unwrap_or_default(),
            id: measure.id,
            title: measure.title,
            description: measure.description,
            quarter: measure.quarter,
        })
        .collect();
    let contributes_to = match objective.contributes_to {
        Some(target) => visible_objective(sight, target).await.ok().map(|target| TargetView {
            id: target.id,
            reference: reference(target.id),
            title: target.title,
        }),
        None => None,
    };
    let progress = if key_results.is_empty() {
        0
    } else {
        let sum: usize = key_results.iter().map(|result| usize::from(result.progress)).sum();
        u8::try_from(sum / key_results.len()).unwrap_or(100)
    };
    Ok(ObjectiveView {
        id: objective.id,
        reference: reference(objective.id),
        title: objective.title,
        description: objective.description,
        contributes_to,
        key_results,
        measures,
        progress,
    })
}

/// The current year as a period key, the page's default.
#[must_use]
pub fn this_year() -> String {
    laravel::now().year().to_string()
}
