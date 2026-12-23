//! Bundle `wiki` (#34, first slice #35; CHT-08, GRD-04): the wiki of a team
//! space, stored in the GitLab group wiki of the space's team
//! (`okf/architecture/wiki.md`).
//!
//! The rules and the requests are in the crate `ulb_bundle_wiki`; this
//! module keeps the platform's copy of the pages, checks the rights and
//! writes through the outbox ([`sync`]):
//!
//! * **See:** whoever sees the space (`spaces::require_visible`, else
//!   `404`).
//! * **Edit:** the key [`EDIT`] on the space's team (roles, #9), else `403`;
//!   the role "Leitung" holds it.
//! * **GitLab:** the space's team must be linked to its GitLab team group
//!   (bundle `gitlab-sync`, `gitlab_group_links`); that group's wiki is the
//!   space's wiki. Without a link the wiki is empty and cannot be written
//!   (`422`).

mod commands;
mod demo;
pub mod links;
pub mod models;
mod page;
mod search;
pub mod sync;

use laravel::db;
use laravel::prelude::*;
use serde::Serialize;
use serde_json::json;
use ulb_bundle_wiki::{self as rules, Refusal, Text};
use ulb_core::space::Slot;
use ulb_core::{Classified, InformationClass};

pub use models::{WikiPage, WikiPageFile, WikiPageLink};

use crate::bundles::gitlab_sync::models::GitLabGroupLink;
use crate::bundles::gitlab_sync::settings::GitLab;
use crate::org::load_tree;
use crate::references::classes;
use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;
use crate::spaces::{Space, SpaceSlot, require_visible};

/// The bundle's key.
pub const KEY: &str = rules::KEY;

/// The key that lets a member create and change the pages of the team's
/// wiki.
pub const EDIT: &str = "wiki.edit";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &[crate::bundles::gitlab_sync::KEY],
        description: "Wiki of a team space, stored in the GitLab group wiki of the team (CHT-08, GRD-04).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: EDIT,
        root_only: false,
        description: "Create and change the wiki pages of the spaces of teams in the scope; they are stored in GitLab.",
    }
}

inventory::submit! {
    SpaceSlot { slot: Slot::Wiki, bundle: KEY, path: "/wiki/spaces/{space_id}" }
}

/// A page's copy holds what the team wrote for its colleagues: intranet
/// data, like the space's own row [D]. A V3 space's pages exist only in
/// zone V3, because zone N refuses V3 spaces.
impl Classified for WikiPage {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Which work items a page documents: intranet like both sides [D] (#36).
impl Classified for WikiPageLink {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Which page a file of its space belongs to: intranet like the page and
/// the file [D] (#36).
impl Classified for WikiPageFile {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The page `page_id` in the wiki of space `space_id`.
#[must_use]
pub fn wiki_path(space_id: u64, page_id: u64) -> String {
    format!("/wiki/spaces/{space_id}?page={page_id}")
}

/// `pending`: a change waits for GitLab.
pub const PENDING: &str = "pending";

/// The prefix of a wiki page's class row (`WIKI-12`, CLS-02.3); wiki pages
/// have no reference badge of their own.
pub const PREFIX: &str = "WIKI";

/// The highest class of a wiki page: GitLab, where it lives, is cleared up
/// to V2 [V].
pub const CEILING: InformationClass = InformationClass::V2;

inventory::submit! {
    classes::ClassedType {
        prefix: PREFIX,
        may_edit: page_may_edit,
        space_of: page_space,
        in_space: pages_in,
        reads_anyway: classes::nobody,
        ceiling: CEILING,
    }
}

/// The wiki pages of space `space_id`.
fn pages_in(space_id: u64) -> classes::NumbersFuture {
    Box::pin(async move {
        Ok(WikiPage::query()
            .filter(WikiPage::space_id.eq(space_id))
            .get()
            .await?
            .into_iter()
            .map(|page| page.id)
            .collect())
    })
}

/// Whether `user_id` may edit wiki page `number`.
fn page_may_edit(user_id: u64, number: u64) -> classes::BoolFuture {
    Box::pin(async move {
        let page = WikiPage::find(number).await?.or_abort(404)?;
        let (space, _) = visible_page(user_id, page.space_id, number).await?;
        may_edit(user_id, &space).await
    })
}

fn page_space(number: u64) -> classes::SpaceFuture {
    Box::pin(async move { Ok(WikiPage::find(number).await?.map(|page| page.space_id)) })
}
/// `synced`: the copy is GitLab's.
pub const SYNCED: &str = "synced";
/// `failed`: GitLab refused the last change for good.
pub const FAILED: &str = "failed";

/// A page in the list of a wiki: no text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageSummary {
    pub id: u64,
    pub title: String,
    /// GitLab's path of the page; `None` until GitLab created it.
    pub slug: Option<String>,
    /// `pending`, `synced` or `failed`.
    pub sync_state: String,
    pub version: u64,
    /// Its confidentiality class (CLS-02.14).
    pub class: &'static str,
}

/// One page with its text. No person: who changed a page is read in
/// GitLab's history of the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageView {
    pub id: u64,
    pub space_id: u64,
    pub title: String,
    pub slug: Option<String>,
    pub content: String,
    /// `markdown`, or the format GitLab keeps of a page made there.
    pub format: String,
    /// The version an edit names, so it cannot overwrite a newer text.
    pub version: u64,
    pub sync_state: String,
    /// The page in GitLab, once it is there and GitLab is configured.
    pub web_url: Option<String>,
    /// Its confidentiality class, default and service (CLS-02.13).
    pub class: classes::ClassView,
}

/// Where a space's wiki lives in GitLab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Store {
    /// The team group's full path, such as `ulb/it/web`.
    pub group_path: String,
    /// The wiki in GitLab, when GitLab is configured.
    pub web_url: Option<String>,
}

/// The wiki of a space as both doors and the page show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WikiView {
    pub space_id: u64,
    /// `None` while the space's team is not linked to a GitLab group: then
    /// the wiki has no pages and cannot be written.
    pub gitlab: Option<Store>,
    /// Whether the caller holds [`EDIT`] on the space's team.
    pub can_edit: bool,
    /// The pages by title, ignoring case.
    pub pages: Vec<PageSummary>,
}

/// The `422` or `413` of a refused title or text.
fn refused(refusal: &Refusal) -> laravel::Error {
    laravel::abort_with(422, refusal.to_string())
}

/// Whether `space` is above what GitLab is cleared for: a V3 space has no
/// wiki pages, neither pulled nor written (CLS-02.3).
#[must_use]
pub fn secret_space(space: &Space) -> bool {
    classes::needs_clearance(crate::spaces::class_of(space))
}

/// `422` for a V3 space: nothing of it goes to or comes from GitLab.
///
/// # Errors
///
/// `422` when [`secret_space`].
pub fn refuse_secret_space(space: &Space) -> laravel::Result<()> {
    if secret_space(space) {
        return Err(laravel::abort_with(
            422,
            "a V3 space has no wiki pages (GitLab is cleared up to V2)",
        ));
    }
    Ok(())
}

/// The link of the space's team to its GitLab team group, if any.
///
/// # Errors
///
/// A database error.
pub async fn team_link(space: &Space) -> laravel::Result<Option<GitLabGroupLink>> {
    GitLabGroupLink::query()
        .filter(GitLabGroupLink::org_unit_id.eq(space.team_id) & GitLabGroupLink::level.eq("team"))
        .first()
        .await
}

/// The base URL of the configured GitLab, without a trailing `/`.
fn gitlab_url() -> Option<String> {
    laravel::config()
        .section::<GitLab>()
        .url
        .as_deref()
        .map(|url| url.trim_end_matches('/').to_owned())
        .filter(|url| !url.is_empty())
}

fn wiki_url(base: &str, group_path: &str) -> String {
    format!("{base}/groups/{group_path}/-/wikis")
}

/// Whether `user_id` may edit the wiki of `space`.
async fn may_edit(user_id: u64, space: &Space) -> laravel::Result<bool> {
    let tree = load_tree().await?;
    Ok(crate::roles::actor(user_id).await?.holds(&tree, EDIT, space.team_id))
}

/// `403` unless `user_id` holds [`EDIT`] on the team of `space`.
async fn require_edit(user_id: u64, space: &Space) -> laravel::Result<()> {
    let tree = load_tree().await?;
    crate::roles::actor(user_id)
        .await?
        .require(&tree, EDIT, space.team_id)
        .map_err(|error| crate::roles::refused(&error))
}

fn summary(page: WikiPage, class: InformationClass) -> PageSummary {
    PageSummary {
        id: page.id,
        title: page.title,
        slug: page.slug,
        sync_state: page.sync_state,
        version: page.version,
        class: class.label(),
    }
}

async fn view_of(page: WikiPage) -> laravel::Result<PageView> {
    let link = GitLabGroupLink::query()
        .filter(GitLabGroupLink::group_id.eq(page.group_id))
        .first()
        .await?;
    let web_url = match (gitlab_url(), link, page.slug.as_deref()) {
        (Some(base), Some(link), Some(slug)) => Some(format!("{}/{slug}", wiki_url(&base, &link.group_path))),
        _ => None,
    };
    Ok(PageView {
        class: classes::view(PREFIX, page.id).await?,
        id: page.id,
        space_id: page.space_id,
        title: page.title,
        slug: page.slug,
        content: page.content,
        format: page.format,
        version: page.version,
        sync_state: page.sync_state,
        web_url,
    })
}

/// The wiki of space `space_id` as `user_id` sees it.
///
/// # Errors
///
/// `404` when the space is hidden; a database error.
pub async fn wiki(user_id: u64, space_id: u64) -> laravel::Result<WikiView> {
    let space = require_visible(user_id, space_id).await?;
    let link = team_link(&space).await?;
    let mut pages = match &link {
        Some(link) => {
            WikiPage::query()
                .filter(WikiPage::space_id.eq(space.id) & WikiPage::group_id.eq(link.group_id))
                .get()
                .await?
        }
        None => Vec::new(),
    };
    pages.sort_by_key(|page| (page.title.to_lowercase(), page.id));
    Ok(WikiView {
        space_id: space.id,
        gitlab: link.map(|link| Store {
            web_url: gitlab_url().map(|base| wiki_url(&base, &link.group_path)),
            group_path: link.group_path,
        }),
        can_edit: may_edit(user_id, &space).await?,
        pages: {
            let found = classes::classes_of(PREFIX, &pages.iter().map(|page| page.id).collect::<Vec<_>>()).await?;
            pages
                .into_iter()
                .map(|page| {
                    let class = found.get(&page.id).copied().unwrap_or(classes::UNCLASSED);
                    summary(page, class)
                })
                .collect()
        },
    })
}

/// Page `page_id` of space `space_id`, `404` unless `user_id` sees the
/// space and the page is one of its wiki.
async fn visible_page(user_id: u64, space_id: u64, page_id: u64) -> laravel::Result<(Space, WikiPage)> {
    let space = require_visible(user_id, space_id).await?;
    let page = WikiPage::find(page_id)
        .await?
        .filter(|page| page.space_id == space.id)
        .or_abort(404)?;
    Ok((space, page))
}

/// Page `page_id` of space `space_id` with its text.
///
/// # Errors
///
/// `404` for a hidden space or a page of another space; a database error.
pub async fn page(user_id: u64, space_id: u64, page_id: u64) -> laravel::Result<PageView> {
    let (_, page) = visible_page(user_id, space_id, page_id).await?;
    view_of(page).await
}

/// `409` when another page of `space` already has the slug `title` gives.
async fn require_free_title(space: &Space, title: &str, except: Option<u64>) -> laravel::Result<()> {
    let slug = rules::slug_of(title);
    let taken = WikiPage::query()
        .filter(WikiPage::space_id.eq(space.id))
        .get()
        .await?
        .into_iter()
        .filter(|page| Some(page.id) != except)
        .any(|page| {
            page.slug
                .as_deref()
                .map_or_else(|| rules::slug_of(&page.title), str::to_owned)
                == slug
        });
    if taken {
        return Err(laravel::abort_with(409, "the wiki has a page of this title already"));
    }
    Ok(())
}

/// `user_id` writes the new page `title` with `content` into the wiki of
/// space `space_id`. The page waits (`pending`) until the outbox created it
/// in GitLab.
///
/// # Errors
///
/// `404` for a hidden space, `403` without [`EDIT`], `422` for a bad title
/// or text or a team without GitLab group, `409` for a title the wiki has
/// already; a database error.
pub async fn create(user_id: u64, space_id: u64, title: &str, content: &str) -> laravel::Result<PageView> {
    create_classed(user_id, space_id, title, content, &classes::Asked::default()).await
}

/// As [`create`], with the class asked for and the catalog service the
/// page names (CLS-02.3): none asked, the service's docs class or V2. A
/// page lives in GitLab, which is cleared up to V2, so a page holds
/// nothing above V2 [V].
///
/// # Errors
///
/// As [`create`]; `422` for a class below the default or above V2, or a
/// service the catalog does not hold.
pub async fn create_classed(
    user_id: u64,
    space_id: u64,
    title: &str,
    content: &str,
    asked: &classes::Asked<'_>,
) -> laravel::Result<PageView> {
    let space = require_visible(user_id, space_id).await?;
    require_edit(user_id, &space).await?;
    let class = classes::check(asked, crate::spaces::class_of(&space), CEILING).await?;
    let title = rules::check_title(title).map_err(|refusal| refused(&refusal))?;
    rules::check_content(content).map_err(|refusal| refused(&refusal))?;
    let link = team_link(&space)
        .await?
        .ok_or_else(|| laravel::abort_with(422, "the space's team is not linked to a GitLab group"))?;
    require_free_title(&space, &title, None).await?;
    let page = db::transaction(async |_| {
        let page = laravel::model::create!(WikiPage {
            space_id: space.id,
            group_id: link.group_id,
            title: title.clone(),
            content: content.to_owned(),
            format: rules::FORMAT,
            version: 1_u64,
            sync_state: PENDING
        })
        .await?;
        classes::store(PREFIX, page.id, space.id, &class).await?;
        crate::references::personal_data::propose(PREFIX, page.id, space.id, &format!("{title}\n{content}")).await?;
        let key = format!("{}:page-{}", sync::CREATE_KIND, page.id);
        crate::outbox::record(sync::CREATE_KIND, &key, &json!({ "page": page.id })).await?;
        Ok::<_, laravel::Error>(page)
    })
    .await?;
    view_of(page).await
}

/// What an edit asks for: a new title, a new text, or both, on the version
/// the editor read.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Edit {
    pub title: Option<String>,
    pub content: Option<String>,
    pub version: u64,
}

/// `user_id` changes page `page_id` of space `space_id`. Accepted: the page
/// waits (`pending`) until GitLab took the change.
///
/// # Errors
///
/// `404` for a hidden space or a page of another space, `403` without
/// [`EDIT`], `422` in a V3 space or for a bad title or text, `409` when the page changed
/// since `version`, is not in GitLab yet, or the new title is taken; a
/// database error.
pub async fn change(user_id: u64, space_id: u64, page_id: u64, edit: Edit) -> laravel::Result<PageView> {
    let (space, page) = visible_page(user_id, space_id, page_id).await?;
    require_edit(user_id, &space).await?;
    refuse_secret_space(&space)?;
    let title = match edit.title.as_deref() {
        Some(title) => rules::check_title(title).map_err(|refusal| refused(&refusal))?,
        None => page.title.clone(),
    };
    let content = edit.content.unwrap_or_else(|| page.content.clone());
    rules::check_content(&content).map_err(|refusal| refused(&refusal))?;
    if page.slug.is_none() && page.sync_state == PENDING {
        return Err(laravel::abort_with(
            409,
            "the page is not in GitLab yet: change it once it is",
        ));
    }
    if title != page.title {
        require_free_title(&space, &title, Some(page.id)).await?;
    }
    let text = Text { title, content };
    if text
        == (Text {
            title: page.title.clone(),
            content: page.content.clone(),
        })
        && edit.version == page.version
    {
        return view_of(page).await;
    }
    // A page whose creation GitLab refused is created again with the new text.
    let kind = if page.slug.is_none() {
        sync::CREATE_KIND
    } else {
        sync::UPDATE_KIND
    };
    let (id, version, now) = (
        page.id.cast_signed(),
        edit.version.cast_signed(),
        laravel::now().timestamp(),
    );
    let (title, content) = (text.title.clone(), text.content.clone());
    db::transaction(async |_| {
        let changed = db::query!(
            "UPDATE wiki_pages SET title = {title}, content = {content}, version = version + 1,
                 sync_state = 'pending', updated_at = {now}
             WHERE id = {id} AND version = {version}"
        )
        .update()
        .await?;
        if changed == 0 {
            return Err(laravel::abort_with(
                409,
                "the page changed since this version: read it again and repeat the change",
            ));
        }
        crate::references::personal_data::propose(PREFIX, page.id, space.id, &format!("{title}\n{content}")).await?;
        let key = format!("{kind}:page-{}:{}", page.id, laravel::str::uuid7());
        crate::outbox::record(kind, &key, &json!({ "page": page.id })).await?;
        Ok::<_, laravel::Error>(())
    })
    .await?;
    let page = WikiPage::find(page_id).await?.or_abort(404)?;
    view_of(page).await
}
