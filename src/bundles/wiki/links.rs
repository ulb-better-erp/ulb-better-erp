//! Wiki pages linked with work items, and the files of a page (#36,
//! CHT-06; `okf/architecture/wiki.md`).
//!
//! * **Link:** a page of a team's space documents work items of the same
//!   team (`ulb_bundle_wiki::check_link`); the link is shown on both sides.
//!   Who holds [`EDIT`](super::EDIT) on the team links and unlinks.
//! * **Files:** a page's files are rows of `space_files` in its space
//!   (origin `wiki`, the bundle `files` stores them); attaching needs
//!   `files.upload` on the team, like a work item's files.
//! * **One level deep:** a page shows its own files and the own files of
//!   its linked work items; a work item shows its own files and the own
//!   files of its linked pages. Nothing further: the files of another page
//!   linked to the same work item stay on that page.
//!
//! The bundle `work-items` is an optional integration: switched off in
//! the space, a page links nothing and shows no work items. The bundle
//! `files` likewise: switched off, no side shows files.

use laravel::db;
use serde::Serialize;
use ulb_bundle_files::Origin;
use ulb_bundle_wiki::{self as rules, LinkRefusal, MAX_FILES, MAX_LINKS};

use super::models::{WikiPageFile, WikiPageLink};
use super::{WikiPage, require_edit, visible_page, wiki_path};
use crate::bundles::files::{self, SpaceFile};
use crate::bundles::gitlab_sync::items::visible_item;
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::bundles::work_items::{self, ItemFileView, is_on_in};
use crate::models::User;
use crate::spaces::Space;

/// A work item linked to a page, with its own files. No person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkedItem {
    /// `WI-<n>`.
    pub id: String,
    pub number: u64,
    pub title: String,
    /// `opened` or `closed`.
    pub state: String,
    /// The work item's full page.
    pub url: String,
    /// Its own files, newest first; empty while files are off.
    pub files: Vec<ItemFileView>,
}

/// What a page shows beside its text: its linked work items and its files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageLinks {
    pub page_id: u64,
    /// Whether the bundle `work-items` is on in the page's space; off, the
    /// page links nothing.
    pub work_items: bool,
    /// The linked work items the caller sees, by number.
    pub items: Vec<LinkedItem>,
    /// The page's own files, newest first; `None` while files are off.
    pub files: Option<Vec<ItemFileView>>,
}

/// A page linked to a work item, with its own files. No person.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkedPage {
    pub id: u64,
    pub space_id: u64,
    pub title: String,
    /// The page in the space's wiki.
    pub url: String,
    /// Its own files, newest first; empty while files are off.
    pub files: Vec<ItemFileView>,
    /// Its confidentiality class (CLS-02.14).
    pub class: &'static str,
}

fn refused(refusal: LinkRefusal) -> laravel::Error {
    laravel::abort_with(refusal.status(), refusal.to_string())
}

inventory::submit! {
    files::FileHolder { origin: Origin::Wiki.key(), prefix: super::PREFIX, held: held_files }
}

/// The pages the files `ids` are attached to.
fn held_files(ids: &[u64]) -> files::HeldFuture<'_> {
    Box::pin(async move {
        Ok(WikiPageFile::query()
            .filter(WikiPageFile::space_file_id.is_in(ids))
            .get()
            .await?
            .into_iter()
            .map(|row| (row.space_file_id, row.wiki_page_id))
            .collect())
    })
}

/// The own files of `page`, newest first, at most [`MAX_FILES`]; `None`
/// while files are off in its space.
async fn own_files(page: &WikiPage) -> laravel::Result<Option<Vec<ItemFileView>>> {
    if !is_on_in(files::KEY, page.space_id).await? {
        return Ok(None);
    }
    let rows = WikiPageFile::query()
        .filter(WikiPageFile::wiki_page_id.eq(page.id))
        .order_by(WikiPageFile::id.desc())
        .limit(MAX_FILES)
        .get()
        .await?;
    let ids: Vec<u64> = rows.iter().map(|row| row.space_file_id).collect();
    let stored = SpaceFile::query()
        .filter(SpaceFile::id.is_in(&ids) & SpaceFile::space_id.eq(page.space_id))
        .get()
        .await?;
    Ok(Some(
        ids.iter()
            .filter_map(|id| stored.iter().find(|file| file.id == *id).cloned())
            .map(ItemFileView::from)
            .collect(),
    ))
}

/// The own files of `item` that `user` sees; none while it has no space
/// or files are off there.
async fn item_files(user: &User, item: &WorkItem) -> laravel::Result<Vec<ItemFileView>> {
    match work_items::files_of(user.id, item).await {
        Ok(files) => Ok(files),
        Err(error) if error.status() == 409 => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// The links and files of `page` as `user` sees them.
async fn links_of(user: &User, page: &WikiPage) -> laravel::Result<PageLinks> {
    let work_items_on = is_on_in(work_items::KEY, page.space_id).await?;
    let mut items = Vec::new();
    if work_items_on {
        let links = WikiPageLink::query()
            .filter(WikiPageLink::wiki_page_id.eq(page.id))
            .order_by(WikiPageLink::work_item_id)
            .limit(MAX_LINKS)
            .get()
            .await?;
        for link in links {
            // A work item the caller does not see is left out, not refused.
            let Ok(item) = visible_item(user, link.work_item_id).await else {
                continue;
            };
            items.push(LinkedItem {
                files: item_files(user, &item).await?,
                id: format!("WI-{}", item.id),
                number: item.id,
                url: format!("/work-items/{}", item.id),
                title: item.title,
                state: item.state,
            });
        }
    }
    Ok(PageLinks {
        page_id: page.id,
        work_items: work_items_on,
        items,
        files: own_files(page).await?,
    })
}

/// The links and files of page `page_id` of space `space_id`.
///
/// # Errors
///
/// `404` for a hidden space or a page of another space; a database error.
pub async fn page_links(user: &User, space_id: u64, page_id: u64) -> laravel::Result<PageLinks> {
    let (_, page) = visible_page(user.id, space_id, page_id).await?;
    links_of(user, &page).await
}

/// The work items of the space's team that `page` could link, newest
/// first: `(number, title)`. Empty while work items are off.
///
/// # Errors
///
/// A database error.
pub async fn candidates(user_id: u64, space: &Space, linked: &PageLinks) -> laravel::Result<Vec<(u64, String)>> {
    if !linked.work_items {
        return Ok(Vec::new());
    }
    let rows = WorkItem::query()
        .filter(WorkItem::org_unit_id.eq(space.team_id))
        .order_by(WorkItem::id.desc())
        .limit(ulb_bundle_work_items::CARDS)
        .get()
        .await?;
    // A flagged or deleted work item is not offered (#591).
    let rows = crate::v4_flags::retain_visible(user_id, "WI", rows, |item| item.id).await?;
    Ok(rows
        .into_iter()
        .filter(|item| linked.items.iter().all(|linked| linked.number != item.id))
        .map(|item| (item.id, item.title))
        .collect())
}

/// `user` links page `page_id` of space `space_id` with work item
/// `number`. Linking twice changes nothing.
///
/// # Errors
///
/// `404` for a hidden space, page or work item, `403` without
/// [`EDIT`](super::EDIT), `422` for a work item of another team, `409`
/// while work items are off or at [`MAX_LINKS`]; a database error.
pub async fn link(user: &User, space_id: u64, page_id: u64, number: u64) -> laravel::Result<PageLinks> {
    let (space, page) = visible_page(user.id, space_id, page_id).await?;
    require_edit(user.id, &space).await?;
    let item = visible_item(user, number).await?;
    rules::check_link(
        space.team_id,
        item.org_unit_id,
        is_on_in(work_items::KEY, space.id).await?,
    )
    .map_err(refused)?;
    let (page_id, item_id, now, max) = (
        page.id.cast_signed(),
        item.id.cast_signed(),
        laravel::now().timestamp(),
        MAX_LINKS.cast_signed(),
    );
    // One statement: the limits hold under concurrent links, and a second
    // link of the same pair is no error.
    let added = db::query!(
        "INSERT INTO wiki_page_links (wiki_page_id, work_item_id, created_at, updated_at)
         SELECT {page_id}, {item_id}, {now}, {now}
         WHERE (SELECT count(*) FROM wiki_page_links WHERE wiki_page_id = {page_id}) < {max}
           AND (SELECT count(*) FROM wiki_page_links WHERE work_item_id = {item_id}) < {max}
         ON CONFLICT (wiki_page_id, work_item_id) DO NOTHING"
    )
    .update()
    .await?;
    if added == 0 {
        let present = WikiPageLink::query()
            .filter(WikiPageLink::wiki_page_id.eq(page.id) & WikiPageLink::work_item_id.eq(item.id))
            .count()
            .await?;
        if present == 0 {
            return Err(refused(LinkRefusal::TooMany));
        }
    }
    links_of(user, &page).await
}

/// `user` removes the link of page `page_id` of space `space_id` to work
/// item `number`; removing a link that is not there changes nothing.
///
/// # Errors
///
/// `404` for a hidden space or page, `403` without
/// [`EDIT`](super::EDIT); a database error.
pub async fn unlink(user: &User, space_id: u64, page_id: u64, number: u64) -> laravel::Result<PageLinks> {
    let (space, page) = visible_page(user.id, space_id, page_id).await?;
    require_edit(user.id, &space).await?;
    let (page_id, item_id) = (page.id.cast_signed(), number.cast_signed());
    db::query!("DELETE FROM wiki_page_links WHERE wiki_page_id = {page_id} AND work_item_id = {item_id}")
        .update()
        .await?;
    links_of(user, &page).await
}

/// `409` unless files are on in the page's space.
async fn require_files(page: &WikiPage) -> laravel::Result<()> {
    if is_on_in(files::KEY, page.space_id).await? {
        Ok(())
    } else {
        Err(laravel::abort_with(
            409,
            "Dateien sind im Raum dieser Seite ausgeschaltet.",
        ))
    }
}

/// `404`, `409` or `403` before anything about the file is read: who may
/// not attach learns nothing about its content.
///
/// # Errors
///
/// As named; a database error.
pub async fn require_attach(user: &User, space_id: u64, page_id: u64) -> laravel::Result<(Space, WikiPage)> {
    let (space, page) = visible_page(user.id, space_id, page_id).await?;
    require_files(&page).await?;
    files::require_upload(user.id, &space).await?;
    Ok((space, page))
}

/// `user` attaches `bytes` as `name` to page `page_id` of space
/// `space_id`: a file of the space with origin `wiki`, and the row that
/// ties it to the page, in one transaction.
///
/// # Errors
///
/// As [`require_attach`] and `files::upload` (`422`, `413`); a database or
/// store error.
pub async fn attach(
    user: &User,
    space_id: u64,
    page_id: u64,
    name: &str,
    bytes: Vec<u8>,
) -> laravel::Result<ItemFileView> {
    let (space, page) = require_attach(user, space_id, page_id).await?;
    let (user_id, page_id) = (user.id, page.id);
    let file = db::transaction(async |_| {
        let view = files::upload(user_id, space.id, name, bytes, Origin::Wiki).await?;
        laravel::model::create!(WikiPageFile {
            wiki_page_id: page_id,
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

/// The pages linked to `item` that `user` sees, by title, each with its
/// own files: the pages of the wiki of the item's team space.
///
/// # Errors
///
/// A database error.
pub async fn pages_of(user: &User, item: &WorkItem) -> laravel::Result<Vec<LinkedPage>> {
    let Some(space) = work_items::visible_space(user.id, item).await? else {
        return Ok(Vec::new());
    };
    let page_ids: Vec<u64> = WikiPageLink::query()
        .filter(WikiPageLink::work_item_id.eq(item.id))
        .limit(MAX_LINKS)
        .get()
        .await?
        .into_iter()
        .map(|link| link.wiki_page_id)
        .collect();
    let mut pages = WikiPage::query()
        .filter(WikiPage::id.is_in(&page_ids) & WikiPage::space_id.eq(space.id))
        .get()
        .await?;
    pages.sort_by_key(|page| (page.title.to_lowercase(), page.id));
    let classes =
        crate::references::classes::classes_of(super::PREFIX, &pages.iter().map(|page| page.id).collect::<Vec<_>>())
            .await?;
    let mut linked = Vec::with_capacity(pages.len());
    for page in pages {
        linked.push(LinkedPage {
            files: own_files(&page).await?.unwrap_or_default(),
            class: classes
                .get(&page.id)
                .copied()
                .unwrap_or(crate::references::classes::UNCLASSED)
                .label(),
            url: wiki_path(page.space_id, page.id),
            id: page.id,
            space_id: page.space_id,
            title: page.title,
        });
    }
    Ok(linked)
}

/// The pages linked to work item `number`, if `user` sees it.
///
/// # Errors
///
/// `404` for a hidden work item; a database error.
pub async fn item_pages(user: &User, number: u64) -> laravel::Result<Vec<LinkedPage>> {
    let item = visible_item(user, number).await?;
    pages_of(user, &item).await
}
