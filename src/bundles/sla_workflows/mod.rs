//! Bundle `sla-workflows` (#46, first slice #47; TKT-05, TKT-07, TKT-08):
//! the central catalog of request categories. Each names the flow its
//! tickets run on and its SLA; the rules (deadline in service hours, checks)
//! are in the crate `ulb_bundle_sla_workflows`
//! (`okf/architecture/sla-workflows.md`).
//!
//! * **Read the catalog:** every signed-in account; the team picks a
//!   category on a ticket.
//! * **Edit the catalog:** [`MANAGE`] on the root unit: one catalog for the
//!   whole department, kept by a role the service team can hold (TKT-08,
//!   conflict C11).
//! * **Use it:** bundle tickets asks [`deadline`] for a ticket's SLA
//!   deadline and [`workflow_of`] for the flow a category names.

mod commands;
mod demo;
mod models;
mod page;

use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::Value;
use ulb_bundle_sla_workflows::category::{self, Input, MAX_CATEGORIES};
use ulb_bundle_sla_workflows::sla::{self, Sla};
use ulb_core::{Classified, InformationClass};

pub use models::SlaCategory;

use crate::org::load_tree;
use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;

/// The bundle's key.
pub const KEY: &str = ulb_bundle_sla_workflows::KEY;

/// The key that edits the central catalog, held on the root unit.
pub const MANAGE: &str = "sla_workflows.manage";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["approvals", "workflows"],
        description: "Central catalog of request categories: the flow each one's tickets run on and its SLA, \
            deadlines in service hours (TKT-05, TKT-07, TKT-08).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: MANAGE,
        root_only: true,
        description: "Edit the central catalog of request categories, their flows and SLAs (a role the service \
            team can hold).",
    }
}

inventory::submit! {
    crate::registry::search::NotSearchable {
        bundle: KEY,
        reason: "a short catalog of categories, all on its one page /sla-categories",
    }
}

/// A category names a workflow and times, no account [D].
impl Classified for SlaCategory {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A category as the catalog shows it.
#[derive(Debug, Clone, Serialize)]
pub struct CategoryView {
    pub id: u64,
    pub name: String,
    pub workflow_id: Option<u64>,
    /// The workflow's name; none for the one bound to tickets.
    pub workflow: Option<String>,
    pub sla: Sla,
    /// The SLA in German words.
    pub sla_text: String,
}

fn sla_of(row: &SlaCategory) -> laravel::Result<Sla> {
    serde_json::from_value(row.sla.0.clone()).map_err(|error| laravel::abort_with(500, error.to_string()))
}

async fn view(row: SlaCategory) -> laravel::Result<CategoryView> {
    let sla = sla_of(&row)?;
    let workflow = match row.workflow_id {
        Some(id) => crate::bundles::workflows::Workflow::find(id)
            .await?
            .map(|workflow| workflow.name),
        None => None,
    };
    Ok(CategoryView {
        id: row.id,
        sla_text: sla::describe(&sla),
        name: row.name,
        workflow_id: row.workflow_id,
        workflow,
        sla,
    })
}

/// The catalog, by name.
///
/// # Errors
///
/// A database error.
pub async fn index() -> laravel::Result<Vec<CategoryView>> {
    let mut rows = SlaCategory::query().get().await?;
    rows.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        out.push(view(row).await?);
    }
    Ok(out)
}

/// Whether `user_id` edits the catalog: [`MANAGE`] on the root unit.
///
/// # Errors
///
/// A database error.
pub async fn may_manage(user_id: u64) -> laravel::Result<bool> {
    let tree = load_tree().await?;
    let Some(root) = tree.root() else { return Ok(false) };
    Ok(crate::roles::actor(user_id).await?.holds(&tree, MANAGE, root))
}

async fn require_manage(user_id: u64) -> laravel::Result<()> {
    if may_manage(user_id).await? {
        Ok(())
    } else {
        Err(laravel::abort_with(403, format!("needs {MANAGE} on the root unit")))
    }
}

/// The input of a command, checked: the shape, the name and SLA, and that
/// the workflow exists.
async fn checked(input: &Value) -> laravel::Result<(Input, String)> {
    let input: Input =
        serde_json::from_value(input.clone()).map_err(|error| laravel::abort_with(422, error.to_string()))?;
    let input = category::check(input).map_err(|problem| laravel::abort_with(422, problem))?;
    if let Some(id) = input.workflow_id
        && crate::bundles::workflows::Workflow::find(id).await?.is_none()
    {
        return Err(laravel::abort_with(422, format!("workflow {id} does not exist")));
    }
    let sla = serde_json::to_string(&input.sla).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    Ok((input, sla))
}

fn taken(error: &laravel::Error) -> bool {
    error.to_string().contains("sla_categories_name_unique") || error.to_string().contains("duplicate key")
}

/// `user_id` adds a category: `input` holds `name`, `workflow_id` and
/// `sla`. One statement, so the limit and the unique name hold when two
/// managers add at once.
///
/// # Errors
///
/// `403` without [`MANAGE`] on the root; `422` for a refused input, an
/// unknown workflow or a full catalog; `409` for a name taken; a database
/// error.
pub async fn store(user_id: u64, input: &Value) -> laravel::Result<CategoryView> {
    require_manage(user_id).await?;
    let (input, json) = checked(input).await?;
    let (name, workflow, creator, now) = (
        input.name.clone(),
        input.workflow_id.map(u64::cast_signed),
        user_id.cast_signed(),
        laravel::now().timestamp(),
    );
    let max = i64::try_from(MAX_CATEGORIES).unwrap_or(i64::MAX);
    let id: Option<i64> = laravel::db::query!(
        "INSERT INTO sla_categories (name, workflow_id, sla, created_by, created_at, updated_at)
         SELECT {name}, {workflow}, CAST({json} AS jsonb), {creator}, {now}, {now}
         WHERE (SELECT count(*) FROM sla_categories) < {max}
         ON CONFLICT (name) DO NOTHING
         RETURNING id"
    )
    .scalar()
    .await?;
    let Some(id) = id else {
        let full = usize::try_from(SlaCategory::query().count().await?).unwrap_or(MAX_CATEGORIES) >= MAX_CATEGORIES;
        return Err(if full {
            laravel::abort_with(422, format!("the catalog holds at most {MAX_CATEGORIES} categories"))
        } else {
            laravel::abort_with(409, format!("a category named {:?} exists already", input.name))
        });
    };
    let row = SlaCategory::find(id.cast_unsigned())
        .await?
        .ok_or_else(|| laravel::abort(500))?;
    view(row).await
}

/// `user_id` changes category `id`. Tickets keep the deadline they got
/// until their category is set again **[V]**.
///
/// # Errors
///
/// `403` without [`MANAGE`]; `404` for an unknown category; `422`, `409`
/// as [`store`]; a database error.
pub async fn update(user_id: u64, id: u64, input: &Value) -> laravel::Result<CategoryView> {
    require_manage(user_id).await?;
    SlaCategory::find(id).await?.ok_or_else(|| laravel::abort(404))?;
    let (input, json) = checked(input).await?;
    let (name, workflow, now) = (
        input.name.clone(),
        input.workflow_id.map(u64::cast_signed),
        laravel::now().timestamp(),
    );
    let result = laravel::db::query!(
        "UPDATE sla_categories SET name = {name}, workflow_id = {workflow}, sla = CAST({json} AS jsonb),
         updated_at = {now} WHERE id = {id}"
    )
    .statement()
    .await;
    if let Err(error) = result {
        return Err(if taken(&error) {
            laravel::abort_with(409, format!("a category named {:?} exists already", input.name))
        } else {
            error
        });
    }
    let row = SlaCategory::find(id).await?.ok_or_else(|| laravel::abort(404))?;
    view(row).await
}

/// `user_id` removes category `id`; its tickets keep their deadline and
/// lose the category.
///
/// # Errors
///
/// `403` without [`MANAGE`]; `404` for an unknown category; a database
/// error.
pub async fn delete(user_id: u64, id: u64) -> laravel::Result<()> {
    require_manage(user_id).await?;
    let removed = laravel::db::query!("DELETE FROM sla_categories WHERE id = {id}")
        .update()
        .await?;
    if removed == 0 {
        return Err(laravel::abort(404));
    }
    Ok(())
}

/// The category `id`, if it exists.
///
/// # Errors
///
/// A database error.
pub async fn find(id: u64) -> laravel::Result<Option<CategoryView>> {
    match SlaCategory::find(id).await? {
        Some(row) => Ok(Some(view(row).await?)),
        None => Ok(None),
    }
}

/// The SLA deadline of a ticket of category `id` that arrived at `opened`
/// (TKT-05.4); none for an unknown category.
///
/// # Errors
///
/// `500` for a stored SLA the rules refuse; a database error.
pub async fn deadline(id: u64, opened: Timestamp) -> laravel::Result<Option<Timestamp>> {
    let Some(row) = SlaCategory::find(id).await? else {
        return Ok(None);
    };
    let due = sla::due(opened, &sla_of(&row)?).map_err(|problem| laravel::abort_with(500, problem))?;
    Ok(Some(due))
}

/// The workflow category `id` names; none for an unknown category or one
/// that runs on the workflow bound to tickets (TKT-07).
///
/// # Errors
///
/// A database error.
pub async fn workflow_of(id: u64) -> laravel::Result<Option<u64>> {
    Ok(SlaCategory::find(id).await?.and_then(|row| row.workflow_id))
}
