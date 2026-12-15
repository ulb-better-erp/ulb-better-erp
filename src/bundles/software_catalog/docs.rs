//! TechDocs of catalog entities (#340, CAT-01): the Markdown docs of the
//! entity's GitLab project, read on demand (`ulb_bundle_software_catalog::docs`).
//!
//! * The folder's file list is asked for at most once a minute per project
//!   and folder; pages and pictures are cached by blob id, so a changed
//!   file shows on the next open and an unchanged one costs nothing.
//! * Without an answer from GitLab the last list read is used and the page
//!   says so; without one either, `502`.
//! * Only entities this zone admits (a V3 entity's docs only in zone V3),
//!   only paths of the docs folder, only raster pictures.

use std::collections::BTreeSet;

use laravel::db;
use serde::Serialize;
use ulb_bundle_gitlab_sync::api::Failure;
use ulb_bundle_software_catalog::Entity;
use ulb_bundle_software_catalog::docs::{self as rules, DocsRef, Files, NavItem, Page, Site};

use super::models::{CatalogDocBlob, CatalogDocSite, CatalogEntity, CatalogSource};
use crate::bundles::gitlab_sync::settings::connect;

/// How long a folder's file list is used without asking GitLab again.
pub const FRESH_SECONDS: i64 = 60;

/// Largest picture served.
pub const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;

/// An entity's docs as the page shows them.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocsView {
    /// Markdown docs read from the project.
    Site {
        site: Site,
        page: Page,
        /// Whether GitLab did not answer and an older list is shown.
        stale: bool,
    },
    /// A prebuilt site: the page links to it.
    Link { url: String },
}

/// The project an entity was read from, if any.
async fn project_of(entity: &Entity) -> laravel::Result<Option<u64>> {
    let reference = entity.reference.to_string();
    let Some(row) = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(reference.as_str())).await? else {
        return Ok(None);
    };
    Ok(
        CatalogSource::first_where(CatalogSource::source.eq(row.source.as_str()))
            .await?
            .and_then(|source| source.gitlab_project_id),
    )
}

/// Whether `entity` has docs the catalog can show or link.
#[must_use]
pub fn has_docs(entity: &Entity) -> bool {
    matches!(rules::docs_ref(entity), Some(Ok(_)))
}

/// The folder's files: the cached list while fresh, else GitLab's, else
/// the cached one marked stale.
async fn files_of(project: u64, dir: &str) -> laravel::Result<(Files, bool)> {
    let cached = CatalogDocSite::query()
        .filter(CatalogDocSite::gitlab_project_id.eq(project))
        .filter(CatalogDocSite::dir.eq(dir))
        .first()
        .await?;
    let now = laravel::now().timestamp();
    let parsed = cached
        .as_ref()
        .and_then(|row| serde_json::from_value::<Files>(row.files.0.clone()).ok());
    if let (Some(row), Some(files)) = (&cached, &parsed)
        && (now - row.read_at).as_secs() < FRESH_SECONDS
    {
        return Ok((files.clone(), false));
    }
    let read = match connect() {
        Ok((_, http)) => rules::files(&http, project, dir).await,
        Err(_) => Err(Failure::Unreachable("GitLab is not configured".to_owned())),
    };
    match (read, parsed) {
        (Ok(files), _) => {
            store_files(project, dir, &files).await?;
            Ok((files, false))
        }
        (Err(_), Some(files)) => Ok((files, true)),
        (Err(failure), None) => Err(laravel::abort_with(502, format!("GitLab: {failure}"))),
    }
}

/// The bytes of blob `blob` of `project`: cached, else from GitLab.
async fn blob(project: u64, blob: &str, most: usize) -> laravel::Result<Vec<u8>> {
    if let Some(row) = CatalogDocBlob::first_where(CatalogDocBlob::blob_id.eq(blob)).await? {
        return rules::decode(&row.content_base64).map_err(|problem| laravel::abort_with(500, problem));
    }
    let (_, http) = connect().map_err(|_| laravel::abort_with(502, "GitLab is not configured"))?;
    let bytes = rules::bytes(&http, project, blob, most)
        .await
        .map_err(|failure| laravel::abort_with(502, format!("GitLab: {failure}")))?;
    store_blob(blob, &bytes).await?;
    Ok(bytes)
}

/// Keeps `bytes` as the content of `blob` (one statement).
///
/// # Errors
///
/// A database error.
pub async fn store_blob(blob: &str, bytes: &[u8]) -> laravel::Result<()> {
    let (content, now) = (rules::encode(bytes), laravel::now().timestamp());
    db::query!(
        "INSERT INTO catalog_doc_blobs (blob_id, content_base64, created_at, updated_at)
         VALUES ({blob}, {content}, {now}, {now}) ON CONFLICT (blob_id) DO NOTHING"
    )
    .statement()
    .await?;
    Ok(())
}

/// Keeps `files` as the list of `project`'s folder `dir`, read now.
///
/// # Errors
///
/// A database error.
pub async fn store_files(project: u64, dir: &str, files: &Files) -> laravel::Result<()> {
    let json = serde_json::to_string(files).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    db::query!(
        "INSERT INTO catalog_doc_sites (gitlab_project_id, dir, files, read_at, created_at, updated_at)
         VALUES ({project}, {dir}, CAST({json} AS jsonb), {now}, {now}, {now})
         ON CONFLICT (gitlab_project_id, dir) DO UPDATE SET files = EXCLUDED.files,
             read_at = EXCLUDED.read_at, updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    Ok(())
}

async fn text(project: u64, id: &str) -> laravel::Result<String> {
    String::from_utf8(blob(project, id, rules::MAX_PAGE_BYTES).await?)
        .map_err(|_| laravel::abort_with(502, "the page is no UTF-8 text"))
}

/// The first page of the navigation, depth first.
fn first_page(nav: &[NavItem]) -> Option<String> {
    nav.iter().find_map(|item| match item {
        NavItem::Page { path, .. } => Some(path.clone()),
        NavItem::Section { items, .. } => first_page(items),
        NavItem::Link { .. } => None,
    })
}

/// The site of `entity`, its folder's files below the docs folder, and
/// whether they are stale; or the prebuilt site to link.
async fn site_of(entity: &Entity) -> laravel::Result<Result<(u64, Site, Files, bool), String>> {
    if !super::meta::docs_admitted(&super::meta::values_of(&entity.reference.to_string()).await?) {
        return Err(laravel::abort_with(
            404,
            format!(
                "zone {} does not admit the documentation's confidentiality class",
                crate::zones::ZONE
            ),
        ));
    }
    let dir = match rules::docs_ref(entity) {
        None => {
            return Err(laravel::abort_with(
                404,
                "the entity has no docs (backstage.io/techdocs-ref)",
            ));
        }
        Some(Err(problem)) => return Err(laravel::abort_with(422, problem)),
        Some(Ok(DocsRef::Url { url })) => return Ok(Err(url)),
        Some(Ok(DocsRef::Dir { path })) => path,
    };
    let project = project_of(entity)
        .await?
        .ok_or_else(|| laravel::abort_with(404, "the docs are read from the entity's GitLab project; it has none"))?;
    let (files, stale) = files_of(project, &dir).await?;
    let mkdocs = match &files.mkdocs {
        Some(id) => Some(text(project, id).await?),
        None => None,
    };
    let fallback = entity
        .text("metadata.title")
        .unwrap_or(&entity.reference.name)
        .to_owned();
    let probe = rules::site(&dir, mkdocs.as_deref(), &fallback, &BTreeSet::new());
    let pages: BTreeSet<String> = files
        .in_docs(&probe.docs_dir)
        .into_keys()
        .filter(|path| rules::is_page(path))
        .collect();
    let site = rules::site(&dir, mkdocs.as_deref(), &fallback, &pages);
    Ok(Ok((project, site, files, stale)))
}

/// The docs of `entity`, page `page` (default: `index.md`, else the first
/// of the navigation).
///
/// # Errors
///
/// `404` without docs or for a page that is not in the docs folder; `422`
/// for an annotation the catalog cannot follow; `502` when GitLab cannot
/// be asked and nothing is cached; a database error.
pub async fn docs(entity: &Entity, page: Option<&str>) -> laravel::Result<DocsView> {
    let (project, site, files, stale) = match site_of(entity).await? {
        Ok(found) => found,
        Err(url) => return Ok(DocsView::Link { url }),
    };
    let in_docs = files.in_docs(&site.docs_dir);
    let path = match page {
        Some(page) => rules::normalise("", page).map_err(|problem| laravel::abort_with(404, problem))?,
        None if in_docs.contains_key("index.md") => "index.md".to_owned(),
        None => first_page(&site.nav).ok_or_else(|| laravel::abort_with(404, "the docs folder has no page"))?,
    };
    let id = in_docs
        .get(&path)
        .filter(|_| rules::is_page(&path))
        .ok_or_else(|| laravel::abort_with(404, format!("`{path}` is no page of the docs")))?;
    let markdown = text(project, id).await?;
    let names: BTreeSet<String> = in_docs.keys().cloned().collect();
    let page = rules::render(&path, &markdown, &names);
    Ok(DocsView::Site { site, page, stale })
}

/// A picture of `entity`'s docs folder: its type and bytes.
///
/// # Errors
///
/// `404` for a path that is no picture of the docs folder; as [`docs`].
pub async fn picture(entity: &Entity, path: &str) -> laravel::Result<(&'static str, Vec<u8>)> {
    let Ok((project, site, files, _)) = site_of(entity).await? else {
        return Err(laravel::abort(404));
    };
    let path = rules::normalise("", path).map_err(|problem| laravel::abort_with(404, problem))?;
    let mime = rules::image_type(&path).ok_or_else(|| laravel::abort_with(404, "no picture"))?;
    let in_docs = files.in_docs(&site.docs_dir);
    let id = in_docs
        .get(&path)
        .ok_or_else(|| laravel::abort_with(404, format!("`{path}` is no picture of the docs")))?;
    Ok((mime, blob(project, id, MAX_IMAGE_BYTES).await?))
}
