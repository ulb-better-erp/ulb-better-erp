//! Bundle `penpot-link` (#78, slice #79; ANF-10): links from a requirement
//! to designs in the department's Penpot (`PENPOT_URL`, default Penpot's
//! own cloud). The rules (which URLs are designs of that instance, titles)
//! are in the crate `ulb_bundle_penpot_link`; this module stores the links
//! and offers them to the doors.
//!
//! * **A link** stores the design's URL, its Penpot file ID, a title and
//!   optionally a preview image, a file of the requirement's space. Penpot's
//!   content is never fetched, copied or synchronised [D]: the platform
//!   holds no Penpot token, and a preview the team chose stays as it was
//!   approved.
//! * **Read:** whoever reads the requirement (its space, or its submitter,
//!   who sees no preview: the file belongs to a space they do not see).
//! * **Write (add, remove):** `requirements.write` on the space's team.

mod commands;
mod demo;
mod models;

use laravel::config::Section;
use laravel::db;
use serde::Serialize;
use ulb_bundle_penpot_link as rules;
use ulb_core::{Classified, InformationClass};

pub use models::PenpotLink;

use crate::bundles::files::SpaceFile;
use crate::bundles::requirements::{self, readable_space};
use crate::registry::BundleEntry;
use crate::registry::search::NotSearchable;

/// The bundle's key.
pub const KEY: &str = rules::KEY;

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["requirements", "files"],
        description: "Links from requirements to Penpot designs: URL, title and preview image, no sync of Penpot \
            content (ANF-10).",
    }
}

inventory::submit! {
    NotSearchable {
        bundle: KEY,
        reason: "a link is found through its requirement, whose title and sections the requirements source searches",
    }
}

/// A link names a requirement, a URL of the department's Penpot and a
/// title: intranet data like the requirement [D].
impl Classified for PenpotLink {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The Penpot instance from the environment.
#[derive(Debug, Clone, Section)]
pub struct Penpot {
    /// Base URL of the department's Penpot, `https://host`.
    #[env("PENPOT_URL")]
    pub url: Option<String>,
}

/// The host links must point to.
///
/// # Errors
///
/// `500` for a misconfigured `PENPOT_URL`.
pub fn host() -> laravel::Result<String> {
    let configured = laravel::config().section::<Penpot>().url.clone();
    rules::instance_host(rules::instance(configured.as_deref())).map_err(|problem| laravel::abort_with(500, problem))
}

/// A link as the views show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkView {
    pub id: u64,
    pub url: String,
    pub title: String,
    /// The preview's download, for who sees the space; else `None`.
    pub preview_url: Option<String>,
}

/// The links of a requirement with whether the viewer may change them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Links {
    pub links: Vec<LinkView>,
    pub may_write: bool,
    /// The Penpot host new links must point to.
    pub host: String,
}

/// `422` with every problem, one per line.
fn refused(problems: &[String]) -> laravel::Error {
    laravel::abort_with(422, problems.join("\n"))
}

/// The links of requirement `id` for `user_id`.
///
/// # Errors
///
/// `404` for a requirement the caller does not read; a database error.
pub async fn list(user_id: u64, id: u64) -> laravel::Result<Links> {
    let space_id = readable_space(user_id, id).await?;
    let space = crate::spaces::find_visible(user_id, space_id).await?;
    let may_write = match &space {
        Some(space) => requirements::may_write(user_id, space).await?,
        None => false,
    };
    let rows = PenpotLink::query()
        .filter(PenpotLink::requirement_id.eq(id))
        .order_by(PenpotLink::id)
        .get()
        .await?;
    Ok(Links {
        links: rows
            .into_iter()
            .map(|row| LinkView {
                preview_url: row
                    .preview_file_id
                    .filter(|_| space.is_some())
                    .map(|file| format!("/files/spaces/{space_id}/{file}")),
                id: row.id,
                url: row.url,
                title: row.title,
            })
            .collect(),
        may_write,
        host: host()?,
    })
}

/// Links requirement `id` with the design at `url`.
///
/// # Errors
///
/// `404` for a hidden requirement, `403` without `requirements.write`,
/// `422` with every problem (URL, title, preview not an image of the
/// space, the design already linked, too many links); a database error.
pub async fn store(user_id: u64, id: u64, url: &str, title: &str, preview: Option<u64>) -> laravel::Result<Links> {
    let (_, space) = requirements::visible(user_id, id).await?;
    let tree = crate::org::load_tree().await?;
    crate::roles::require(user_id, &tree, requirements::WRITE, space.team_id).await?;
    let host = host()?;
    let design = rules::check_url(url, &host);
    let title = rules::check_title(title);
    let mut problems = Vec::new();
    if let Err(problem) = &design {
        problems.push(format!("url: {problem}"));
    }
    if let Err(problem) = &title {
        problems.push(format!("title: {problem}"));
    }
    if let Some(file) = preview {
        let image = SpaceFile::find(file)
            .await?
            .filter(|found| found.space_id == space.id && found.content_type.starts_with("image/"));
        if image.is_none() {
            problems.push(format!("preview_file_id: {file} ist kein Bild dieses Raums."));
        }
    }
    let existing = PenpotLink::query()
        .filter(PenpotLink::requirement_id.eq(id))
        .get()
        .await?;
    if existing.len() >= rules::MAX_LINKS {
        problems.push(format!(
            "Eine Anforderung hat höchstens {} Penpot-Verknüpfungen.",
            rules::MAX_LINKS
        ));
    }
    if let Ok(design) = &design
        && existing.iter().any(|link| link.file_id == design.file_id)
    {
        problems.push("url: Dieses Design ist schon verknüpft.".to_owned());
    }
    let (Ok(design), Ok(title), true) = (design, title, problems.is_empty()) else {
        return Err(refused(&problems));
    };
    let now = laravel::now().timestamp();
    let (link_url, file_id) = (design.url, design.file_id);
    // The unique (requirement, file) refuses a parallel second link.
    db::query!(
        "INSERT INTO penpot_links (requirement_id, url, file_id, title, preview_file_id, created_by, created_at, updated_at)
         VALUES ({id}, {link_url}, {file_id}, {title}, {preview}, {user_id}, {now}, {now})
         ON CONFLICT (requirement_id, file_id) DO NOTHING"
    )
    .statement()
    .await?;
    list(user_id, id).await
}

/// Removes link `link_id` of requirement `id`.
///
/// # Errors
///
/// `404` for a hidden requirement or a link of another one, `403` without
/// `requirements.write`; a database error.
pub async fn destroy(user_id: u64, id: u64, link_id: u64) -> laravel::Result<Links> {
    let (_, space) = requirements::visible(user_id, id).await?;
    let tree = crate::org::load_tree().await?;
    crate::roles::require(user_id, &tree, requirements::WRITE, space.team_id).await?;
    let deleted = PenpotLink::query()
        .filter(PenpotLink::id.eq(link_id) & PenpotLink::requirement_id.eq(id))
        .delete()
        .await?;
    if deleted == 0 {
        return Err(laravel::abort_with(404, "no such link"));
    }
    list(user_id, id).await
}
