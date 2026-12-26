//! Bundle `work-items` (#21, slice #22: WI-01, WI-08, WI-11;
//! `okf/architecture/work-items.md`): a team's work items as cards in its
//! space, a click shows the short info, "Groß öffnen" the full page with
//! thread, details, GitLab and files side by side. The work items are the
//! read model of the bundle `gitlab-sync` (its public API only); the pure
//! rules are in the crate `ulb-bundle-work-items`.
//!
//! * **Who sees a work item:** who sees its team's unit (`gitlab-sync`),
//!   else `404`.
//! * **Its space:** the space of its team (one per team), if the caller
//!   sees it. Thread and files live there; the bundle's switch for that
//!   space decides, like for every object of a space.
//! * **Files:** attached with `files.upload` on the team (the bundle
//!   `files` checks it), listed for who sees the space. The bundle `files`
//!   is an optional integration: switched off, the work item has no files.

pub mod checklists;
mod commands;
mod demo;
mod fields;
pub mod flow;
pub mod links;
pub mod measures;
mod models;
mod page;
mod search;

use serde::Serialize;
use ulb_bundle_files::Origin;
use ulb_bundle_work_items::{self as rules, FilesRefusal};
use ulb_core::{Classified, InformationClass};

pub(crate) use commands::item_space;
pub use models::{ChecklistEntry, Measure, MeasurePart, WorkItemFile, WorkItemLink};

use crate::bundles::files::{self, SpaceFile};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::registry::BundleEntry;
use crate::spaces::Space;

/// The bundle's key.
pub const KEY: &str = rules::KEY;

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &[crate::bundles::gitlab_sync::KEY],
        description: "Work items as cards, short info and full page with thread, details, GitLab and files (WI-01, WI-08)",
    }
}

/// Which work item a file of its team's space belongs to: intranet like
/// the work item and the file [D].
impl Classified for WorkItemFile {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Which work item blocks or relates to which: intranet like the work
/// items [D].
impl Classified for WorkItemLink {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A measure's title and which work items and teams belong to it, with
/// their forecast days: intranet like the work items [D].
impl Classified for Measure {
    const CLASS: InformationClass = InformationClass::V2;
}

/// See [`Measure`].
impl Classified for MeasurePart {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Checklist entries of the teams' work: intranet like the artifacts they
/// belong to [D] (a V3 artifact's checklist exists only in zone V3).
impl Classified for ChecklistEntry {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The space of the team that owns `item`, whoever may see it.
///
/// # Errors
///
/// A database error.
pub async fn team_space(item: &WorkItem) -> laravel::Result<Option<Space>> {
    Space::first_where(Space::team_id.eq(item.org_unit_id)).await
}

/// The team's space of `item` if `user_id` sees it, else `None`.
///
/// # Errors
///
/// A database error.
pub async fn visible_space(user_id: u64, item: &WorkItem) -> laravel::Result<Option<Space>> {
    let Some(space) = team_space(item).await? else {
        return Ok(None);
    };
    Ok(crate::spaces::require_visible(user_id, space.id).await.ok())
}

/// Whether `bundle` is on in space `space_id` (with what it depends on).
///
/// # Errors
///
/// A database error.
pub async fn is_on_in(bundle: &str, space_id: u64) -> laravel::Result<bool> {
    let switches = crate::registry::all_switches().await?;
    Ok(ulb_core::registry::is_on(
        bundle,
        Some(space_id),
        &switches,
        &crate::registry::depends_on,
    ))
}

/// A file of a work item as the page and both doors show it. No person:
/// who uploaded it is on the space's file list, under its rules (RCH-02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemFileView {
    pub id: u64,
    pub space_id: u64,
    pub name: String,
    pub size: u64,
    pub content_type: String,
    /// RFC 3339.
    pub uploaded_at: String,
    /// The download on the page.
    pub url: String,
}

impl From<SpaceFile> for ItemFileView {
    fn from(file: SpaceFile) -> Self {
        Self {
            url: format!("/files/spaces/{}/{}", file.space_id, file.id),
            id: file.id,
            space_id: file.space_id,
            name: file.name,
            size: file.size,
            content_type: file.content_type,
            uploaded_at: file.created_at.to_string(),
        }
    }
}

/// `409` with the rule's German text.
fn refused(refusal: FilesRefusal) -> laravel::Error {
    laravel::abort_with(refusal.status(), refusal.to_string())
}

inventory::submit! {
    files::FileHolder { origin: Origin::WorkItem.key(), prefix: crate::bundles::gitlab_sync::items::PREFIX, held: held_files }
}

/// The work items the files `ids` are attached to.
fn held_files(ids: &[u64]) -> files::HeldFuture<'_> {
    Box::pin(async move {
        Ok(WorkItemFile::query()
            .filter(WorkItemFile::space_file_id.is_in(ids))
            .get()
            .await?
            .into_iter()
            .map(|row| (row.space_file_id, row.work_item_id))
            .collect())
    })
}

/// The space that holds the files of `item` for `user_id`.
///
/// # Errors
///
/// `409` without a visible team space or with files switched off there;
/// a database error.
pub async fn files_space(user_id: u64, item: &WorkItem) -> laravel::Result<Space> {
    let space = visible_space(user_id, item).await?;
    let files_on = match &space {
        Some(space) => is_on_in(files::KEY, space.id).await?,
        None => false,
    };
    rules::files_space(space.as_ref().map(|space| space.id), files_on).map_err(refused)?;
    space.ok_or_else(|| refused(FilesRefusal::NoSpace))
}

/// The files of `item`, newest first, at most [`rules::FILES`].
///
/// # Errors
///
/// As [`files_space`]; a database error.
pub async fn files_of(user_id: u64, item: &WorkItem) -> laravel::Result<Vec<ItemFileView>> {
    let space = files_space(user_id, item).await?;
    let links = WorkItemFile::query()
        .filter(WorkItemFile::work_item_id.eq(item.id))
        .order_by(WorkItemFile::id.desc())
        .limit(rules::FILES)
        .get()
        .await?;
    let ids: Vec<u64> = links.iter().map(|link| link.space_file_id).collect();
    let rows = SpaceFile::query()
        .filter(SpaceFile::id.is_in(&ids) & SpaceFile::space_id.eq(space.id))
        .get()
        .await?;
    Ok(ids
        .iter()
        .filter_map(|id| rows.iter().find(|row| row.id == *id).cloned())
        .map(ItemFileView::from)
        .collect())
}

/// `user_id` attaches `bytes` as `name` to `item`: a file of the team's
/// space with origin `work-item`, and the row that ties it to the item, in
/// one transaction.
///
/// # Errors
///
/// As [`files_space`] and `files::upload` (`403` without `files.upload`,
/// `422`, `413`); a database or store error.
pub async fn attach(user_id: u64, item: &WorkItem, name: &str, bytes: Vec<u8>) -> laravel::Result<ItemFileView> {
    let space = files_space(user_id, item).await?;
    let item_id = item.id;
    let file = laravel::db::transaction(async |_| {
        let view = files::upload(user_id, space.id, name, bytes, Origin::WorkItem).await?;
        laravel::model::create!(WorkItemFile {
            work_item_id: item_id,
            space_file_id: view.id
        })
        .await?;
        SpaceFile::find(view.id)
            .await?
            .ok_or_else(|| laravel::abort_with(500, "file row vanished"))
    })
    .await?;
    Ok(ItemFileView::from(file))
}
