//! Bundle `requirements` (#71, first slice #72; ANF-01, ANF-07): requirement
//! documents with numbered sections, versions, approvals and images with
//! markers (`okf/architecture/requirements.md`).
//!
//! The rules (sections, keys, images, markers, what a version changed) are
//! in the crate `ulb_bundle_requirements`; this module stores requirements
//! and their versions and offers them to the doors:
//!
//! * **See a requirement:** whoever sees its space, else `404` alike for a
//!   missing and a hidden one.
//! * **Write one (new requirement, next version):** [`WRITE`] on the
//!   space's team. A version is never changed; a change is the next one,
//!   saved only on top of the newest (`409` otherwise), so two editors
//!   never overwrite each other.
//! * **Approvals (ANF-01, with the bundle `approvals`):** `REQ` names its
//!   writers (every author of a version), so an author never approves. A
//!   new version withdraws every approval of the requirement: approvals
//!   are given to a version, not to a title. The workflow post-function
//!   `requirements.release` records the newest version as released.
//! * **Images (ANF-07):** files of the requirement's space; their markers
//!   are stored in the version and drawn by the client.

mod artifact;
mod commands;
mod demo;
mod models;
mod page;
mod search;

use std::collections::BTreeSet;

use laravel::db;
use serde::Serialize;
use serde_json::Value;
use ulb_bundle_requirements::{self as rules, Changes, Section};
use ulb_core::{Classified, InformationClass};

pub use models::{Requirement, RequirementVersion};

use crate::bundles::approvals::Approval;
use crate::bundles::files::SpaceFile;
use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;
use crate::spaces::Space;

/// The bundle's key.
pub const KEY: &str = rules::KEY;

/// The artifact type: `REQ-12`.
pub const PREFIX: &str = rules::PREFIX;

/// The key that lets an account write requirements of a team's space.
pub const WRITE: &str = "requirements.write";

/// Most requirements a list shows, newest change first.
pub const LIST_LIMIT: u64 = 200;

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["approvals", "workflows"],
        description: "Requirements management: documents with numbered sections, versions, approvals and images with \
            markers (ANF-01, ANF-07).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: WRITE,
        root_only: false,
        description: "Write requirements of a team's space: create them and save their next version.",
    }
}

/// A requirement names its space, title and versions: intranet data like
/// the team's work [D].
impl Classified for Requirement {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A version's sections and images: intranet data like the requirement;
/// its author is an account id, never shown by this bundle [D].
impl Classified for RequirementVersion {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The artifact ID of requirement `id`: `REQ-12`.
#[must_use]
pub fn artifact(id: u64) -> String {
    format!("{PREFIX}-{id}")
}

/// `404` alike for an unknown requirement and one the caller may not see.
fn not_found() -> laravel::Error {
    laravel::abort_with(404, "no visible requirement")
}

/// `422` with every problem, one per line.
fn refused(problems: &[String]) -> laravel::Error {
    laravel::abort_with(422, problems.join("\n"))
}

/// Requirement `id` and its space, if `user_id` sees the space.
///
/// # Errors
///
/// `404`; a database error.
pub async fn visible(user_id: u64, id: u64) -> laravel::Result<(Requirement, Space)> {
    let requirement = Requirement::find(id).await?.ok_or_else(not_found)?;
    let space = crate::spaces::find_visible(user_id, requirement.space_id)
        .await?
        .ok_or_else(not_found)?;
    Ok((requirement, space))
}

/// Whether `user_id` may write requirements of `space`.
///
/// # Errors
///
/// A database error.
pub async fn may_write(user_id: u64, space: &Space) -> laravel::Result<bool> {
    let tree = crate::org::load_tree().await?;
    Ok(crate::roles::actor(user_id)
        .await?
        .require(&tree, WRITE, space.team_id)
        .is_ok())
}

async fn require_write(user_id: u64, space: &Space) -> laravel::Result<()> {
    let tree = crate::org::load_tree().await?;
    crate::roles::require(user_id, &tree, WRITE, space.team_id).await?;
    Ok(())
}

/// Title and sections checked by the rules, and every image a file of
/// `space`.
async fn checked(space: &Space, title: &str, sections: &Value) -> laravel::Result<(String, Vec<Section>)> {
    let title = rules::check_title(title);
    let sections = rules::check_content(sections);
    let mut problems = Vec::new();
    if let Err(problem) = &title {
        problems.push(format!("title: {problem}"));
    }
    if let Err(found) = &sections {
        problems.extend(found.iter().cloned());
    }
    if let Ok(sections) = &sections {
        let wanted = rules::files_of(sections);
        let found: BTreeSet<u64> = SpaceFile::query()
            .filter(SpaceFile::space_id.eq(space.id) & SpaceFile::id.is_in(&wanted))
            .get()
            .await?
            .iter()
            .map(|file| file.id)
            .collect();
        for missing in wanted.iter().filter(|id| !found.contains(id)) {
            problems.push(format!("sections: Bild {missing} ist keine Datei dieses Raums."));
        }
    }
    match (title, sections) {
        (Ok(title), Ok(sections)) if problems.is_empty() => Ok((title, sections)),
        _ => Err(refused(&problems)),
    }
}

fn json_of(sections: &[Section]) -> laravel::Result<String> {
    serde_json::to_string(sections).map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// Creates a requirement in `space_id` with its first version.
///
/// # Errors
///
/// `404` for a hidden space, `403` without [`WRITE`], `422` with every
/// problem of title and sections; a database error.
pub async fn create(user_id: u64, space_id: u64, title: &str, sections: &Value) -> laravel::Result<Detail> {
    let space = crate::spaces::require_visible(user_id, space_id).await?;
    require_write(user_id, &space).await?;
    let (title, sections) = checked(&space, title, sections).await?;
    let json = json_of(&sections)?;
    let id = db::transaction(async |_tx| {
        let now = laravel::now().timestamp();
        let id: Option<i64> = db::query!(
            "INSERT INTO requirements (space_id, title, created_by, current_version, created_at, updated_at)
             VALUES ({space_id}, {title}, {user_id}, 1, {now}, {now}) RETURNING id"
        )
        .scalar()
        .await?;
        let id = id.ok_or_else(|| laravel::abort_with(500, "the requirement was not stored"))?;
        db::query!(
            "INSERT INTO requirement_versions (requirement_id, number, title, sections, author_id, created_at, updated_at)
             VALUES ({id}, 1, {title}, CAST({json} AS jsonb), {user_id}, {now}, {now})"
        )
        .statement()
        .await?;
        Ok(id)
    })
    .await?;
    show(user_id, id.cast_unsigned(), None).await
}

/// Saves the next version of requirement `id` on top of version `base`.
/// Withdraws every approval of the requirement: the new version waits for
/// its own.
///
/// # Errors
///
/// `404` for a hidden requirement, `403` without [`WRITE`], `422` with
/// every problem, `409` when `base` is not the newest version (someone
/// saved in between) or nothing changed; a database error.
pub async fn update(user_id: u64, id: u64, base: i32, title: &str, sections: &Value) -> laravel::Result<Detail> {
    let (requirement, space) = visible(user_id, id).await?;
    require_write(user_id, &space).await?;
    let (title, sections) = checked(&space, title, sections).await?;
    if base != requirement.current_version {
        return Err(laravel::abort_with(
            409,
            format!(
                "Version {base} ist nicht mehr die neueste: inzwischen gibt es Version {}. Bitte neu laden.",
                requirement.current_version
            ),
        ));
    }
    let before = version(id, base).await?;
    if before.title == title && read_sections(&before) == sections {
        return Err(laravel::abort_with(409, "Nichts geändert: die Version bleibt."));
    }
    let json = json_of(&sections)?;
    let next = base + 1;
    let artifact = artifact(id);
    db::transaction(async |_tx| {
        let now = laravel::now().timestamp();
        // Moves only from the version the check saw: a parallel save loses
        // here, never as a duplicate key.
        let moved: Option<i64> = db::query!(
            "UPDATE requirements SET current_version = {next}, title = {title}, updated_at = {now}
             WHERE id = {id} AND current_version = {base} RETURNING id"
        )
        .scalar()
        .await?;
        if moved.is_none() {
            return Err(laravel::abort_with(
                409,
                format!("Version {base} ist nicht mehr die neueste. Bitte neu laden."),
            ));
        }
        db::query!(
            "INSERT INTO requirement_versions (requirement_id, number, title, sections, author_id, created_at, updated_at)
             VALUES ({id}, {next}, {title}, CAST({json} AS jsonb), {user_id}, {now}, {now})"
        )
        .statement()
        .await?;
        Approval::query()
            .filter(Approval::artifact.eq(artifact.as_str()))
            .delete()
            .await?;
        Ok(())
    })
    .await?;
    show(user_id, id, None).await
}

/// Records the newest version of requirement `id` as released; called by
/// the workflow post-function `requirements.release`.
///
/// # Errors
///
/// A database error.
pub async fn release(id: u64) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    db::query!("UPDATE requirements SET released_version = current_version, updated_at = {now} WHERE id = {id}")
        .statement()
        .await?;
    Ok(())
}

async fn version(id: u64, number: i32) -> laravel::Result<RequirementVersion> {
    RequirementVersion::query()
        .filter(RequirementVersion::requirement_id.eq(id) & RequirementVersion::number.eq(number))
        .first()
        .await?
        .ok_or_else(|| laravel::abort_with(404, "no such version"))
}

/// The sections of a stored version; a row the rules refuse now (stored
/// under older rules) shows no section rather than half of one.
fn read_sections(version: &RequirementVersion) -> Vec<Section> {
    rules::check_content(&version.sections.0).unwrap_or_default()
}

fn rfc3339(at: laravel::time::Timestamp) -> String {
    at.to_string()
}

/// A requirement in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    pub id: u64,
    /// `REQ-12`.
    pub r#ref: String,
    pub title: String,
    pub space: SpaceRef,
    pub current_version: i32,
    pub released_version: Option<i32>,
    /// RFC 3339.
    pub updated_at: String,
    pub url: String,
}

/// A space as the views name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpaceRef {
    pub id: u64,
    pub name: String,
}

/// A version in the list of a requirement's versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionEntry {
    pub number: i32,
    pub title: String,
    /// RFC 3339.
    pub created_at: String,
    pub released: bool,
    /// What it changed against the version before (all added for 1).
    pub changes: Changes,
}

/// One requirement as its page and `requirements.show` show it.
#[derive(Debug, Clone, Serialize)]
pub struct Detail {
    pub id: u64,
    pub r#ref: String,
    pub space: SpaceRef,
    pub current_version: i32,
    pub released_version: Option<i32>,
    /// "Umgesetzt wird Version 2. Version 3 wartet noch auf Freigabe."
    pub release_note: Option<String>,
    /// The version shown: the newest unless asked for another.
    pub version: Shown,
    /// Every version, newest first.
    pub versions: Vec<VersionEntry>,
    /// The workflow state's German label, while its type runs on one.
    pub state: Option<String>,
    /// Whether the viewer may save the next version.
    pub may_write: bool,
}

/// The content of one version.
#[derive(Debug, Clone, Serialize)]
pub struct Shown {
    pub number: i32,
    pub title: String,
    pub sections: Vec<Section>,
    /// RFC 3339.
    pub created_at: String,
}

/// Requirement `id` with version `number` (the newest when `None`) as
/// `user_id` sees it.
///
/// # Errors
///
/// `404` for a hidden requirement or an unknown version; a database error.
pub async fn show(user_id: u64, id: u64, number: Option<i32>) -> laravel::Result<Detail> {
    let (requirement, space) = visible(user_id, id).await?;
    let rows = RequirementVersion::query()
        .filter(RequirementVersion::requirement_id.eq(id))
        .order_by(RequirementVersion::number)
        .get()
        .await?;
    let wanted = number.unwrap_or(requirement.current_version);
    let shown = rows
        .iter()
        .find(|row| row.number == wanted)
        .ok_or_else(|| laravel::abort_with(404, "no such version"))?;
    let mut versions = Vec::with_capacity(rows.len());
    let mut before: Vec<Section> = Vec::new();
    for row in &rows {
        let sections = read_sections(row);
        versions.push(VersionEntry {
            number: row.number,
            title: row.title.clone(),
            created_at: rfc3339(row.created_at),
            released: requirement.released_version == Some(row.number),
            changes: rules::changes(&before, &sections),
        });
        before = sections;
    }
    versions.reverse();
    let state = crate::bundles::workflows::document(user_id, &artifact(id))
        .await
        .ok()
        .map(|document| document.state.label);
    Ok(Detail {
        id,
        r#ref: artifact(id),
        space: SpaceRef {
            id: space.id,
            name: space.name.clone(),
        },
        current_version: requirement.current_version,
        released_version: requirement.released_version,
        release_note: rules::release_note(
            requirement.current_version.cast_unsigned(),
            requirement.released_version.map(i32::cast_unsigned),
        ),
        version: Shown {
            number: shown.number,
            title: shown.title.clone(),
            sections: read_sections(shown),
            created_at: rfc3339(shown.created_at),
        },
        versions,
        state,
        may_write: may_write(user_id, &space).await?,
    })
}

/// The requirements of the spaces `user_id` sees (of `space_id` only, when
/// given), newest change first, at most [`LIST_LIMIT`].
///
/// # Errors
///
/// `404` for a hidden `space_id`; a database error.
pub async fn index(user_id: u64, space_id: Option<u64>) -> laravel::Result<Vec<Summary>> {
    let spaces = match space_id {
        Some(id) => vec![crate::spaces::require_visible(user_id, id).await?],
        None => crate::spaces::visible_spaces(user_id).await?,
    };
    let switches = crate::registry::all_switches().await?;
    let spaces: Vec<Space> = spaces
        .into_iter()
        .filter(|space| ulb_core::registry::is_on(KEY, Some(space.id), &switches, &crate::registry::depends_on))
        .collect();
    let ids: Vec<u64> = spaces.iter().map(|space| space.id).collect();
    let rows = Requirement::query()
        .filter(Requirement::space_id.is_in(&ids))
        .order_by(Requirement::updated_at.desc())
        .limit(LIST_LIMIT)
        .get()
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let space = spaces.iter().find(|space| space.id == row.space_id)?;
            Some(Summary {
                r#ref: artifact(row.id),
                url: format!("/requirements/{}", row.id),
                id: row.id,
                title: row.title,
                space: SpaceRef {
                    id: space.id,
                    name: space.name.clone(),
                },
                current_version: row.current_version,
                released_version: row.released_version,
                updated_at: rfc3339(row.updated_at),
            })
        })
        .collect())
}
