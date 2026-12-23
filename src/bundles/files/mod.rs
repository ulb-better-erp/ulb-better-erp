//! Bundle `files` (#32, first slice #33; CHT-07, GRD-04): the files of a
//! space as a sorted list with an origin badge, upload and download through
//! the page, REST and MCP (`okf/architecture/files.md`).
//!
//! The rules (names, size, order, origin, base64) are in the crate
//! `ulb_bundle_files`; this module stores the rows, keeps the bytes in the
//! file store behind its port ([`store`]) and checks the rights:
//!
//! * **See and download:** whoever sees the space
//!   (`spaces::require_visible`, else `404`).
//! * **Upload:** the key `files.upload` on the space's team (roles, #9),
//!   else `403`; the role "Leitung" holds it.

mod commands;
mod demo;
mod models;
mod page;
pub mod store;

use std::collections::BTreeSet;

use laravel::model::create;
use serde::Serialize;
use ulb_bundle_files::{self as rules, FileError, Origin, Sort, SortFields};
use ulb_core::space::Slot;
use ulb_core::{Classified, InformationClass};

pub use models::SpaceFile;

use crate::org::load_tree;
use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;
use crate::spaces::{Space, SpaceSlot, require_visible};

/// The bundle's key.
pub const KEY: &str = rules::KEY;

/// The key that lets a member put files into the team's space.
pub const UPLOAD: &str = "files.upload";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &[],
        description: "Files of a space: sorted list with origin badge, upload and download (CHT-07, GRD-04).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: UPLOAD,
        root_only: false,
        description: "Upload files into the spaces of teams in the scope.",
    }
}

inventory::submit! {
    SpaceSlot { slot: Slot::Files, bundle: KEY, path: "/files/spaces/{space_id}" }
}

/// A file row describes the file: its name, size, type and who uploaded
/// it. Intranet data, like the space's own row [D]; the bytes take the
/// space's class, and a V3 space's files exist only in zone V3, because
/// zone N refuses V3 spaces.
impl Classified for SpaceFile {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The artifacts a file is attached to: `(file id, artifact number)`.
pub type HeldFuture<'a> = std::pin::Pin<Box<dyn Future<Output = laravel::Result<Vec<(u64, u64)>>> + Send + 'a>>;

/// A bundle that attaches files of a space to its artifacts (a work item,
/// a wiki page) declares it here. Such a file is hidden with its artifact:
/// while the artifact is hidden for a reader (flagged as possibly V4, or
/// classed above the reader's clearance), the file is neither listed nor
/// downloaded in the space's files (#995).
pub struct FileHolder {
    /// The origin the bundle uploads with (`Origin::key`).
    pub origin: &'static str,
    /// The prefix of the holding artifact type, such as `WI`.
    pub prefix: &'static str,
    /// The holders among the files `ids`.
    pub held: for<'a> fn(&'a [u64]) -> HeldFuture<'a>,
}

inventory::collect!(FileHolder);

/// Every [`FileHolder`] declaration.
#[must_use]
pub fn holders() -> Vec<&'static FileHolder> {
    inventory::iter::<FileHolder>.into_iter().collect()
}

/// The files among `ids` whose holding artifact is hidden for `user_id`.
async fn hidden_with_holder(user_id: u64, ids: &[u64]) -> laravel::Result<BTreeSet<u64>> {
    let mut hidden = BTreeSet::new();
    if ids.is_empty() {
        return Ok(hidden);
    }
    for holder in holders() {
        let held = (holder.held)(ids).await?;
        let numbers: Vec<u64> = held.iter().map(|(_, number)| *number).collect();
        let gone = crate::v4_flags::hidden(user_id, holder.prefix, &numbers).await?;
        hidden.extend(
            held.iter()
                .filter(|(_, number)| gone.contains(number))
                .map(|(file, _)| *file),
        );
    }
    Ok(hidden)
}

/// A file as the list and the commands show it. The details (size, type,
/// uploader, time) are what the list shows on hover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileView {
    pub id: u64,
    pub space_id: u64,
    pub name: String,
    pub size: u64,
    pub content_type: String,
    /// `upload`, `work-item`, `wiki`, `chat` or `ticket`.
    pub origin: String,
    /// `None` when the viewer may not see the uploader as a person
    /// (RCH-02): the level above a team sees its files, not its people.
    pub uploaded_by: Option<Uploader>,
    /// RFC 3339.
    pub uploaded_at: String,
}

/// Who uploaded a file; the name is `None` for a deleted account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Uploader {
    pub id: u64,
    pub name: Option<String>,
}

fn rejected(error: &FileError) -> laravel::Error {
    match error {
        FileError::TooLarge | FileError::TooLargeForApi => laravel::abort_with(413, error.to_string()),
        _ => laravel::abort_with(422, error.to_string()),
    }
}

/// `403` unless `user_id` holds [`UPLOAD`] on the team of `space`.
pub(crate) async fn require_upload(user_id: u64, space: &Space) -> laravel::Result<()> {
    let tree = load_tree().await?;
    crate::roles::actor(user_id)
        .await?
        .require(&tree, UPLOAD, space.team_id)
        .map_err(|error| crate::roles::refused(&error))
}

/// Whether `user_id` may upload into `space`; the page greys the form out.
async fn may_upload(user_id: u64, space: &Space) -> laravel::Result<bool> {
    let tree = load_tree().await?;
    Ok(crate::roles::actor(user_id).await?.holds(&tree, UPLOAD, space.team_id))
}

/// The files as `viewer_id` sees them: the uploader is named only to who
/// sees them as a person (`org::persons_seen_by`, RCH-02).
async fn views_of(viewer_id: u64, files: Vec<SpaceFile>) -> laravel::Result<Vec<FileView>> {
    let uploaders: BTreeSet<u64> = files.iter().map(|file| file.uploaded_by).collect();
    let seen = crate::org::persons_seen_by(viewer_id, &uploaders).await?;
    let users = crate::models::User::query()
        .filter(crate::models::User::id.is_in(seen.iter().copied().collect::<Vec<_>>()))
        .get()
        .await?;
    Ok(files
        .into_iter()
        .map(|file| FileView {
            id: file.id,
            space_id: file.space_id,
            uploaded_by: seen.contains(&file.uploaded_by).then(|| Uploader {
                id: file.uploaded_by,
                name: users
                    .iter()
                    .find(|user| user.id == file.uploaded_by)
                    .map(|user| user.name.clone()),
            }),
            uploaded_at: file.created_at.to_string(),
            name: file.name,
            size: file.size,
            content_type: file.content_type,
            origin: file.origin,
        })
        .collect())
}

/// The files of space `space_id` that `user_id` sees, in `sort` order.
///
/// # Errors
///
/// `404` when the space is hidden; a database error.
pub async fn list(user_id: u64, space_id: u64, sort: Sort) -> laravel::Result<Vec<FileView>> {
    let space = require_visible(user_id, space_id).await?;
    let mut rows = SpaceFile::query()
        .filter(SpaceFile::space_id.eq(space.id))
        .get()
        .await?;
    let ids: Vec<u64> = rows.iter().map(|row| row.id).collect();
    let hidden = hidden_with_holder(user_id, &ids).await?;
    rows.retain(|row| !hidden.contains(&row.id));
    let mut views = views_of(user_id, rows).await?;
    rules::order(&mut views, sort, |view| SortFields {
        id: view.id,
        name: &view.name,
        size: view.size,
        uploaded_at: &view.uploaded_at,
    });
    Ok(views)
}

/// `user_id` puts `bytes` as `name` into space `space_id`, with `origin`.
/// The row and the bytes are written in this order: a failed store leaves
/// no row behind.
///
/// # Errors
///
/// `404` for a hidden space, `403` without [`UPLOAD`], `422` for a bad
/// name, `413` for a file over the limit; a store or database error.
pub async fn upload(
    user_id: u64,
    space_id: u64,
    name: &str,
    bytes: Vec<u8>,
    origin: Origin,
) -> laravel::Result<FileView> {
    let space = require_visible(user_id, space_id).await?;
    require_upload(user_id, &space).await?;
    let name = rules::check_name(name).map_err(|error| rejected(&error))?;
    rules::check_size(bytes.len()).map_err(|error| rejected(&error))?;
    let content_type = rules::content_type(&bytes);
    let file = laravel::db::transaction(async |_tx| {
        let file = create!(SpaceFile {
            space_id: space.id,
            name: name,
            size: bytes.len() as u64,
            content_type: content_type,
            origin: origin.key(),
            uploaded_by: user_id
        })
        .await?;
        store::put(&rules::storage_path(space.id, file.id), bytes).await?;
        Ok(file)
    })
    .await?;
    views_of(user_id, vec![file])
        .await?
        .pop()
        .ok_or_else(|| laravel::abort_with(500, "the stored file vanished"))
}

/// The file `file_id` of space `space_id` with its bytes, if `user_id` sees
/// the space and the file lies in it.
///
/// # Errors
///
/// `404` for a hidden space, a file of another space or a file whose
/// holder is hidden; a store or database error.
pub async fn download(user_id: u64, space_id: u64, file_id: u64) -> laravel::Result<(FileView, Vec<u8>)> {
    let space = require_visible(user_id, space_id).await?;
    let file = SpaceFile::find(file_id)
        .await?
        .filter(|file| file.space_id == space.id)
        .ok_or_else(|| laravel::abort(404))?;
    // A file of a hidden holder answers like a missing one.
    if !hidden_with_holder(user_id, &[file.id]).await?.is_empty() {
        return Err(laravel::abort(404));
    }
    let bytes = store::get(&rules::storage_path(space.id, file.id)).await?;
    let view = views_of(user_id, vec![file])
        .await?
        .pop()
        .ok_or_else(|| laravel::abort(404))?;
    Ok((view, bytes))
}

inventory::submit! {
    crate::registry::search::NotSearchable { bundle: KEY, reason: "files are found with the record that holds them (work item, wiki page) once #394 adds their source" }
}
