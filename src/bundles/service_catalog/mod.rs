//! Bundle `service-catalog` (#90, first slice #92; SVC-02, SVC-06, SVC-08,
//! SVC-09, SVC-10): the library's internal service catalog, filled from the
//! service drafts in the core data set 2.4
//! (`okf/architecture/service-catalog.md`).
//!
//! The rules (field table, checks, mandatory fields per decision point,
//! phases, the API record, who reads which visibility) are in the crate
//! `ulb_bundle_service_catalog`; this module stores the drafts:
//!
//! * **See a service:** by its visibility (element 1.2): `privat` to members
//!   of the same institution as the unit that looks after it, `lokal` and
//!   `öffentlich` to every signed-in account in a unit. Nobody outside the library
//!   reads the catalog (SVC-10); integrations with an API token come with
//!   bundle integrations (#89) and then read `öffentlich` only.
//! * **Create and edit a draft:** [`MANAGE`] on the unit that looks after it,
//!   a unit whose kind owns services (GRD-11). A new draft needs name and
//!   short description; an edit never empties a field the draft needed at a
//!   decision point it already passed.
//! * **Register (SVC-06):** the list of services is the service register;
//!   it is fed from the drafts and the API sends the same record, keyed by
//!   the data set's API labels (SVC-02).

mod approvals;
mod artifact;
mod commands;
mod demo;
pub mod feedback;
pub mod health;
pub mod ideas;
pub mod lifecycle;
mod models;
mod page;
pub mod parties;
pub mod project;
mod search;

use serde::Serialize;
use serde_json::{Map, Value};
use ulb_bundle_service_catalog::api::{self, Reader, Visibility};
use ulb_bundle_service_catalog::data_set::{self, Definition, Refusal};
use ulb_bundle_service_catalog::parties::Segment;
use ulb_bundle_service_catalog::phase::{self as phases, Phase, Retirement, Step, status};
use ulb_core::org::OrgTree;
use ulb_core::{Classified, InformationClass};

pub use health::{HEALTH, HealthView, IndicatorView};
pub use models::{
    Service, ServiceFeedback, ServiceFeedbackRequest, ServiceHealth, ServiceIdeaIntake, ServiceParty, ServiceProject,
    ServiceWriter,
};

use crate::org::{OrgUnit, load_tree, units_of};
use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;

/// The bundle's key.
pub const KEY: &str = ulb_bundle_service_catalog::KEY;

/// The artifact type of a service: `SV-<id>` is its Service-ID (element 1.1).
pub const PREFIX: &str = "SV";

/// The key that lets a unit create and edit the drafts it looks after.
pub const MANAGE: &str = "service_catalog.manage";

/// Most services of one installation [V]: a library runs dozens of internal
/// services, not thousands.
pub const MAX_SERVICES: usize = 1000;

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["approvals", "workflows"],
        description: "Internal service catalog: service drafts in the core data set 2.4, the service register and \
            its API (SVC-02, SVC-06, SVC-08 to SVC-10).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: MANAGE,
        root_only: false,
        description: "Create and edit the service drafts of this unit or below (core data set, service register).",
    }
}

/// A service description names units and functions, never an account:
/// intranet data [D].
impl Classified for Service {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The bundled field table; `500` if it breaks its own rules (a test reads it).
///
/// # Errors
///
/// `500`.
pub fn definition() -> laravel::Result<Definition> {
    data_set::bundled().map_err(|problem| laravel::abort_with(500, problem))
}

/// Whoever wrote a draft: account ids only, read by the approvals bundle.
impl Classified for ServiceWriter {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Health metrics of a service: intranet data for certain roles [D].
impl Classified for ServiceHealth {
    const CLASS: InformationClass = InformationClass::V2;
}

fn phase_of(row: &Service) -> laravel::Result<Phase> {
    Phase::parse(&row.phase).ok_or_else(|| laravel::abort_with(500, format!("unknown phase {:?}", row.phase)))
}

fn step_of(row: &Service) -> laravel::Result<Step> {
    Step::parse(&row.step).ok_or_else(|| laravel::abort_with(500, format!("unknown step {:?}", row.step)))
}

fn retirement_of(row: &Service) -> Option<Retirement> {
    row.retirement.as_deref().and_then(Retirement::parse)
}

/// The Service-ID of `id`.
#[must_use]
pub fn service_id(id: u64) -> String {
    format!("{PREFIX}-{id}")
}

/// How `units` (the viewer's units) read a service looked after by `owner`.
fn reader(tree: &OrgTree, units: &[u64], owner: u64) -> Reader {
    if units.is_empty() {
        Reader::Outsider
    } else if tree.can_see(units, owner) {
        Reader::Institution
    } else {
        Reader::Member
    }
}

/// Whether a viewer with `units` may read `row`.
fn readable(tree: &OrgTree, units: &[u64], row: &Service) -> bool {
    api::may_read(
        Visibility::of(&row.field_values.0),
        reader(tree, units, row.owner_unit_id),
    )
}

/// One line of the service register.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub id: u64,
    /// `SV-<id>`.
    pub service_id: String,
    pub name: String,
    pub short_description: String,
    pub phase: Phase,
    pub phase_label: &'static str,
    /// The handbook's group of the phase (SLC-09.13).
    pub segment: Segment,
    pub segment_label: &'static str,
    /// The sub-column in the phase (SVC-03).
    pub step: Step,
    pub step_label: &'static str,
    /// Element 1.13, from the phase.
    pub status: &'static str,
    /// Element 1.2.
    pub visibility: &'static str,
    pub owner_unit_id: u64,
    pub owner_unit: String,
}

fn text(values: &Map<String, Value>, key: &str) -> String {
    values.get(key).and_then(Value::as_str).unwrap_or_default().to_owned()
}

async fn unit_name(id: u64) -> laravel::Result<String> {
    Ok(OrgUnit::find(id).await?.map(|unit| unit.name).unwrap_or_default())
}

async fn summary(row: &Service) -> laravel::Result<Summary> {
    let phase = phase_of(row)?;
    let step = step_of(row)?;
    let values = &row.field_values.0;
    Ok(Summary {
        id: row.id,
        service_id: service_id(row.id),
        name: text(values, "name"),
        short_description: text(values, "shortDescription"),
        phase,
        phase_label: phase.label(),
        segment: Segment::of(phase),
        segment_label: Segment::of(phase).label(),
        step,
        step_label: step.label(),
        status: status(phase, retirement_of(row)).map_err(|problem| laravel::abort_with(500, problem))?,
        visibility: Visibility::of(values).word(),
        owner_unit_id: row.owner_unit_id,
        owner_unit: unit_name(row.owner_unit_id).await?,
    })
}

/// The rows `viewer_id` may read, by name.
async fn readable_rows(viewer_id: u64) -> laravel::Result<Vec<Service>> {
    let tree = load_tree().await?;
    let units = units_of(viewer_id).await?;
    // A service of a hidden unit is hidden with it (#600).
    let hidden = crate::org::hidden_by_flag(viewer_id).await?;
    let rows: Vec<Service> = Service::query()
        .order_by(Service::id)
        .get()
        .await?
        .into_iter()
        .filter(|row| readable(&tree, &units, row) && !hidden.contains(&row.owner_unit_id))
        .collect();
    let mut rows = crate::v4_flags::retain_visible(viewer_id, PREFIX, rows, |row| row.id).await?;
    rows.sort_by_key(|row| (text(&row.field_values.0, "name").to_lowercase(), row.id));
    Ok(rows)
}

/// The service register as `viewer_id` sees it, by name (SVC-06).
///
/// # Errors
///
/// A database error.
pub async fn register(viewer_id: u64) -> laravel::Result<Vec<Summary>> {
    let mut out = Vec::new();
    for row in readable_rows(viewer_id).await? {
        out.push(summary(&row).await?);
    }
    Ok(out)
}

/// The service `id` if `viewer_id` may read it; `404` alike for a hidden
/// and a missing one.
///
/// # Errors
///
/// `404`; a database error.
pub async fn find(viewer_id: u64, id: u64) -> laravel::Result<Service> {
    let row = Service::find(id).await?.ok_or_else(|| laravel::abort(404))?;
    let tree = load_tree().await?;
    let units = units_of(viewer_id).await?;
    if readable(&tree, &units, &row)
        && !crate::org::hidden_by_flag(viewer_id)
            .await?
            .contains(&row.owner_unit_id)
    {
        crate::v4_flags::ensure_visible(viewer_id, PREFIX, row.id).await?;
        Ok(row)
    } else {
        Err(laravel::abort(404))
    }
}

/// A field as the page names a gap: its element, label and API label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Gap {
    pub element: String,
    pub key: String,
    pub label: String,
}

/// One service as its page and `service_catalog.show` show it.
#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub summary: Summary,
    /// The record keyed by the data set's API labels, as the API sends it.
    pub record: Map<String, Value>,
    /// The next decision point; none in the last phase.
    pub next_point: Option<u8>,
    /// What the next decision point still needs (#292).
    pub missing: Vec<Gap>,
    /// Whether the viewer may edit the draft and mark it ready or back
    /// to work.
    pub may_edit: bool,
    /// Whether the viewer may ask for the health metrics (SVC-11); the
    /// values themselves come only from `service_catalog.health.show`.
    pub may_see_health: bool,
}

/// Whether `user_id` holds [`MANAGE`] on `unit`.
async fn manages(user_id: u64, unit: u64) -> laravel::Result<bool> {
    let tree = load_tree().await?;
    Ok(crate::roles::actor(user_id).await?.holds(&tree, MANAGE, unit))
}

fn gaps(definition: &Definition, values: &Map<String, Value>, point: u8) -> Vec<Gap> {
    data_set::missing(definition, values, point)
        .into_iter()
        .map(|field| Gap {
            element: field.element.clone(),
            key: field.key.clone(),
            label: field.label.clone(),
        })
        .collect()
}

/// The service `id` as `viewer_id` sees it.
///
/// # Errors
///
/// `404` for a service the viewer may not read; a database error.
pub async fn detail(viewer_id: u64, id: u64) -> laravel::Result<Detail> {
    let row = find(viewer_id, id).await?;
    let definition = definition()?;
    let phase = phase_of(&row)?;
    let tree = load_tree().await?;
    let units = units_of(viewer_id).await?;
    let record = api::record(
        &definition,
        &service_id(row.id),
        &row.field_values.0,
        phase,
        retirement_of(&row),
        reader(&tree, &units, row.owner_unit_id),
    )
    .map_err(|problem| laravel::abort_with(500, problem))?;
    let next_point = phase.decision_point();
    Ok(Detail {
        missing: next_point.map_or_else(Vec::new, |point| gaps(&definition, &row.field_values.0, point)),
        next_point,
        record,
        may_edit: manages(viewer_id, row.owner_unit_id).await?,
        may_see_health: health::sees_health(viewer_id, row.owner_unit_id).await?,
        summary: summary(&row).await?,
    })
}

fn refused(refusals: &[Refusal]) -> laravel::Error {
    let text: Vec<String> = refusals
        .iter()
        .map(|refusal| format!("{}: {}", refusal.field, refusal.message))
        .collect();
    laravel::abort_with(422, text.join("; "))
}

fn needs(missing: &[Gap], when: &str) -> laravel::Error {
    let names: Vec<String> = missing
        .iter()
        .map(|gap| format!("{} ({})", gap.key, gap.label))
        .collect();
    laravel::abort_with(422, format!("{when} needs {}", names.join(", ")))
}

/// Creates a draft looked after by `owner_unit_id` with `input` over the
/// defaults; its product owner is `product_owner`, or the creator.
///
/// # Errors
///
/// `404` for an unknown unit; `403` without [`MANAGE`] on it; `422` for a
/// unit that cannot own services, refused values, a missing name or short
/// description, a product owner the creator may not name, or a full
/// catalog; a database error.
pub async fn create(
    creator_id: u64,
    owner_unit_id: u64,
    input: &Map<String, Value>,
    product_owner: Option<u64>,
) -> laravel::Result<Detail> {
    // Unknown, or hidden by a flag (#600): the same 404.
    crate::org::require_unit(creator_id, owner_unit_id).await?;
    let tree = load_tree().await?;
    if !manages(creator_id, owner_unit_id).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the unit")));
    }
    tree.check_service_owner(owner_unit_id)
        .map_err(|error| laravel::abort_with(422, error.to_string()))?;
    let product_owner = product_owner.unwrap_or(creator_id);
    parties::check_owner(creator_id, product_owner).await?;
    let id = insert_draft(creator_id, owner_unit_id, input).await?;
    parties::start(id, product_owner).await?;
    detail(creator_id, id).await
}

/// Stores a new draft of `owner_unit_id` with `input` over the defaults,
/// written by `creator_id`; answers its number.
///
/// # Errors
///
/// `422` for refused values, a missing name or short description, or a
/// full catalog; a database error.
async fn insert_draft(creator_id: u64, owner_unit_id: u64, input: &Map<String, Value>) -> laravel::Result<u64> {
    let definition = definition()?;
    let values = data_set::check(&definition, input).map_err(|refusals| refused(&refusals))?;
    let values = data_set::with_defaults(&definition, &values);
    let missing = gaps(&definition, &values, 0);
    if !missing.is_empty() {
        return Err(needs(&missing, "a new draft"));
    }
    let json = serde_json::to_string(&values).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let (owner, creator, phase, now) = (
        owner_unit_id.cast_signed(),
        creator_id.cast_signed(),
        Phase::Idea.key(),
        laravel::now().timestamp(),
    );
    let max = i64::try_from(MAX_SERVICES).unwrap_or(i64::MAX);
    // One statement: the limit holds also when two editors create at once.
    let id: Option<i64> = laravel::db::query!(
        "INSERT INTO services (owner_unit_id, phase, field_values, created_by, created_at, updated_at)
         SELECT {owner}, {phase}, CAST({json} AS jsonb), {creator}, {now}, {now}
         WHERE (SELECT count(*) FROM services) < {max}
         RETURNING id"
    )
    .scalar()
    .await?;
    let id =
        id.ok_or_else(|| laravel::abort_with(422, format!("the catalog holds at most {MAX_SERVICES} services")))?;
    record_writer(id.cast_unsigned(), creator_id).await?;
    Ok(id.cast_unsigned())
}

/// Changes the fields `input` names of service `id`; `null` or an empty
/// value clears a field.
///
/// # Errors
///
/// `404` for a service the editor may not read; `403` without [`MANAGE`]
/// on its unit; `422` for refused values or an emptied field the draft
/// needed at a decision point it already passed; a database error.
pub async fn update(editor_id: u64, id: u64, input: &Map<String, Value>) -> laravel::Result<Detail> {
    let row = find(editor_id, id).await?;
    if !manages(editor_id, row.owner_unit_id).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the unit")));
    }
    let definition = definition()?;
    let checked = data_set::check(&definition, input).map_err(|refusals| refused(&refusals))?;
    let mut values = row.field_values.0.clone();
    for key in input.keys() {
        match checked.get(key) {
            Some(value) => values.insert(key.clone(), value.clone()),
            None => values.remove(key),
        };
    }
    let phase = phase_of(&row)?;
    let passed = phase.number() - 1;
    let missing = gaps(&definition, &values, passed);
    if !missing.is_empty() {
        let when = if passed == 0 {
            "a draft".to_owned()
        } else {
            format!("a draft past decision point {passed}")
        };
        return Err(needs(&missing, &when));
    }
    // A ready draft keeps what its decision point asks for.
    if step_of(&row)? == Step::Ready
        && let Some(point) = phase.decision_point()
    {
        let missing = gaps(&definition, &values, point);
        if !missing.is_empty() {
            return Err(needs(&missing, &format!("a draft ready for decision point {point}")));
        }
    }
    let json = serde_json::to_string(&values).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    laravel::db::query!("UPDATE services SET field_values = CAST({json} AS jsonb), updated_at = {now} WHERE id = {id}")
        .statement()
        .await?;
    record_writer(id, editor_id).await?;
    detail(editor_id, id).await
}

/// Counts `user_id` among the writers of service `id`: they never approve
/// its decision points (four-eyes rule).
async fn record_writer(id: u64, user_id: u64) -> laravel::Result<()> {
    let (service, user, now) = (id.cast_signed(), user_id.cast_signed(), laravel::now().timestamp());
    laravel::db::query!(
        "INSERT INTO service_writers (service_id, user_id, created_at, updated_at)
         VALUES ({service}, {user}, {now}, {now})
         ON CONFLICT (service_id, user_id) DO NOTHING"
    )
    .statement()
    .await?;
    Ok(())
}

/// Moves service `id` from `from` to `to` (phase and step) in one statement
/// that holds only while the draft still stands at `from`: two moves at
/// once give one move and one `409`.
async fn move_step(id: u64, from: (Phase, Step), to: (Phase, Step)) -> laravel::Result<()> {
    let (from_phase, from_step, to_phase, to_step) = (from.0.key(), from.1.key(), to.0.key(), to.1.key());
    let now = laravel::now().timestamp();
    let moved = laravel::db::query!(
        "UPDATE services SET phase = {to_phase}, step = {to_step}, updated_at = {now}
         WHERE id = {id} AND phase = {from_phase} AND step = {from_step}"
    )
    .update()
    .await?;
    if moved == 0 {
        return Err(laravel::abort_with(409, "the draft changed meanwhile; reload"));
    }
    Ok(())
}

/// Marks service `id` ready for its next decision point (SVC-03): every
/// field the point needs is filled. Approvals given before start over.
///
/// # Errors
///
/// `404` for a service the editor may not read; `403` without [`MANAGE`]
/// on its unit; `422` for missing fields; `409` for a draft in the last
/// phase, one that is ready already or one that changed meanwhile; a
/// database error.
pub async fn ready(editor_id: u64, id: u64) -> laravel::Result<Detail> {
    let row = find(editor_id, id).await?;
    if !manages(editor_id, row.owner_unit_id).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the unit")));
    }
    let (phase, step) = (phase_of(&row)?, step_of(&row)?);
    let point = phases::ready_point(phase, step).map_err(|problem| laravel::abort_with(409, problem))?;
    let missing = gaps(&definition()?, &row.field_values.0, point);
    if !missing.is_empty() {
        return Err(needs(&missing, &format!("decision point {point}")));
    }
    crate::bundles::approvals::withdraw(&service_id(id)).await?;
    move_step(id, (phase, step), (phase, Step::Ready)).await?;
    detail(editor_id, id).await
}

/// Sends a ready draft back to work (SVC-03); its approvals so far are
/// withdrawn.
///
/// # Errors
///
/// `404`, `403` as [`ready`]; `409` for a draft that is not ready or
/// changed meanwhile; a database error.
pub async fn rework(editor_id: u64, id: u64) -> laravel::Result<Detail> {
    let row = find(editor_id, id).await?;
    if !manages(editor_id, row.owner_unit_id).await? {
        return Err(laravel::abort_with(403, format!("needs {MANAGE} on the unit")));
    }
    let phase = phase_of(&row)?;
    if step_of(&row)? != Step::Ready {
        return Err(laravel::abort_with(409, "the draft is in work already"));
    }
    move_step(id, (phase, Step::Ready), (phase, Step::Working)).await?;
    crate::bundles::approvals::withdraw(&service_id(id)).await?;
    detail(editor_id, id).await
}

/// The approvals bundle calls this once the decision point of service
/// `number` is approved (SVC-04): the draft moves on to its next phase, in
/// work, and the next decision point starts with no approvals. An approval
/// of a draft that is not ready moves nothing; marking it ready withdraws it.
///
/// # Errors
///
/// A database error.
pub async fn advance(number: u64) -> laravel::Result<()> {
    let Some(row) = Service::find(number).await? else {
        return Ok(());
    };
    let (phase, step) = (phase_of(&row)?, step_of(&row)?);
    let Ok(to) = phases::after_approval(phase, step) else {
        return Ok(());
    };
    move_step(number, (phase, step), to).await?;
    crate::bundles::approvals::withdraw(&service_id(number)).await?;
    Ok(())
}

/// The units `user_id` may create drafts for: units whose kind owns
/// services and on which they hold [`MANAGE`], by name.
///
/// # Errors
///
/// A database error.
pub async fn owner_choices(user_id: u64) -> laravel::Result<Vec<(u64, String)>> {
    let tree = load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    let hidden = crate::org::hidden_by_flag(user_id).await?;
    let mut out: Vec<(u64, String)> = OrgUnit::query()
        .get()
        .await?
        .into_iter()
        .filter(|unit| {
            !hidden.contains(&unit.id)
                && tree.check_service_owner(unit.id).is_ok()
                && actor.holds(&tree, MANAGE, unit.id)
        })
        .map(|unit| (unit.id, unit.name))
        .collect();
    out.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::service_id;

    #[test]
    fn the_service_id_is_the_artifact_id() {
        assert_eq!(service_id(7), "SV-7");
    }
}
