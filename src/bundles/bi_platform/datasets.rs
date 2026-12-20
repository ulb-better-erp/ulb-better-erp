//! The dataset registry and its gate (#370, BI-06, DAC-02,
//! `okf/architecture/data-access.md` section 4).
//!
//! [`visible`] is the one place that decides whether a person sees a
//! dataset: the zone admits the highest class of its sources, and the
//! person's clearance on every source's owning unit reaches that source's
//! class (`ulb_core::zone::data_access::may_view`). Every read of the bundle
//! goes through it; a hidden dataset answers `404` like a missing one and
//! is left out of lists without a count. [`access`] adds one way for tile
//! queries only (CLS-01.4): a person cleared for the KPI class of every
//! source, though not the data class, reads aggregates whose every group
//! holds at least the configured minimum of rows.

use serde::Serialize;
use ulb_bundle_bi_platform::{self as rules, DatasetInput, MAX_DATASETS};
use ulb_core::org::OrgTree;
use ulb_core::org::roles::Actor;
use ulb_core::zone::data_access::{self as access, Source};

use super::{BiDataset, MANAGE};
use crate::bundles::software_catalog::data_class;
use crate::org::load_tree;
use crate::zones::ZONE;

/// A dataset as a viewer sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DatasetView {
    pub key: String,
    pub title: String,
    pub description: String,
    pub sources: Vec<String>,
    /// The highest data class of its sources, such as `V2`.
    pub class: String,
}

/// The sources of `references` with their classes and owning units.
async fn sources_of(references: &[String], tree: &OrgTree) -> laravel::Result<Vec<Source>> {
    let mut sources = Vec::with_capacity(references.len());
    for reference in references {
        sources.push(data_class::source(reference, tree).await?);
    }
    Ok(sources)
}

/// How a person may read a dataset (CLS-01.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// Cleared for the data class of every source: every query.
    Full,
    /// Cleared only for the KPI classes: aggregates whose every group holds
    /// at least the configured minimum of rows.
    Aggregates,
}

/// How `actor` may read a dataset computed from `references`, if at all:
/// in full by the data classes (BI-06), else as aggregates by the KPI
/// classes (CLS-01.4). No source, no read.
///
/// # Errors
///
/// A database error.
pub async fn access(actor: &Actor, tree: &OrgTree, references: &[String]) -> laravel::Result<Option<Access>> {
    if visible(actor, tree, references).await? {
        return Ok(Some(Access::Full));
    }
    let mut sources = Vec::with_capacity(references.len());
    for reference in references {
        sources.push(data_class::kpi_source(reference, tree).await?);
    }
    Ok(access::may_view(actor, tree, ZONE, &sources).then_some(Access::Aggregates))
}

/// Whether `actor` may see a dataset computed from `references`: the one
/// gate of the BI platform (BI-06). No source, no view.
///
/// # Errors
///
/// A database error.
pub async fn visible(actor: &Actor, tree: &OrgTree, references: &[String]) -> laravel::Result<bool> {
    let sources = sources_of(references, tree).await?;
    Ok(access::may_view(actor, tree, ZONE, &sources))
}

async fn view(row: BiDataset, tree: &OrgTree) -> laravel::Result<DatasetView> {
    let sources = sources_of(&row.sources.0, tree).await?;
    let class = access::dataset_class(&sources).map_or("V4", |class| class.label());
    Ok(DatasetView {
        key: row.key,
        title: row.title,
        description: row.description,
        sources: row.sources.0,
        class: class.to_owned(),
    })
}

/// The datasets `user_id` may see, by key.
///
/// # Errors
///
/// A database error.
pub async fn index(user_id: u64) -> laravel::Result<Vec<DatasetView>> {
    let tree = load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    let mut shown = Vec::new();
    for row in BiDataset::query().order_by(BiDataset::key).get().await? {
        if visible(&actor, &tree, &row.sources.0).await? {
            shown.push(view(row, &tree).await?);
        }
    }
    Ok(shown)
}

/// The dataset `key`; `404` when it is missing or hidden from `user_id`.
///
/// # Errors
///
/// `404`; a database error.
pub async fn show(user_id: u64, key: &str) -> laravel::Result<DatasetView> {
    let tree = load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    match BiDataset::first_where(BiDataset::key.eq(key)).await? {
        Some(row) if visible(&actor, &tree, &row.sources.0).await? => view(row, &tree).await,
        _ => Err(laravel::abort(404)),
    }
}

/// Registers a dataset. Needs [`MANAGE`] on the root; `422` for a dataset
/// the rules refuse, `409` when the key exists or the registry is full.
///
/// # Errors
///
/// `403`, `409`, `422`; a database error.
pub async fn store(user_id: u64, input: &DatasetInput) -> laravel::Result<DatasetView> {
    let tree = load_tree().await?;
    let root = tree
        .root()
        .ok_or_else(|| laravel::abort_with(403, "no organisation yet"))?;
    crate::roles::actor(user_id)
        .await?
        .require(&tree, MANAGE, root)
        .map_err(|error| crate::roles::refused(&error))?;
    let dataset = rules::check(input).map_err(|error| laravel::abort_with(422, error.to_string()))?;
    register(user_id, &dataset).await?;
    let row = BiDataset::first_where(BiDataset::key.eq(dataset.key.as_str()))
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    view(row, &tree).await
}

/// Stores a checked dataset in one statement: refused when the key exists
/// or the registry holds [`MAX_DATASETS`] already, also when two race.
///
/// # Errors
///
/// `409`; a database error.
pub async fn register(user_id: u64, dataset: &rules::Dataset) -> laravel::Result<()> {
    let sources =
        serde_json::to_string(&dataset.sources).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    let limit = i64::try_from(MAX_DATASETS).unwrap_or(i64::MAX);
    let (key, title, description) = (&dataset.key, &dataset.title, &dataset.description);
    let stored: Option<i64> = laravel::db::query!(
        "INSERT INTO bi_datasets (key, title, description, sources, created_by, created_at, updated_at)
         SELECT {key}, {title}, {description}, CAST({sources} AS jsonb), {user_id}, {now}, {now}
         WHERE (SELECT count(*) FROM bi_datasets) < {limit}
         ON CONFLICT (key) DO NOTHING
         RETURNING id"
    )
    .scalar()
    .await?;
    match stored {
        Some(_) => Ok(()),
        None => Err(laravel::abort_with(
            409,
            format!("dataset `{key}` exists, or the registry holds {MAX_DATASETS} datasets"),
        )),
    }
}
