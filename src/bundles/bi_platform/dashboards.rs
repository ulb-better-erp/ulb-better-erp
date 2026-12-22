//! Dashboards: storage, versions and sharing (#413, BI-10, BI-13, BI-14,
//! `okf/architecture/bi-platform.md`).
//!
//! * A dashboard lives in a space; whoever holds [`EDIT`] on the space's
//!   team saves. Every save appends a version (spec, author, time, origin);
//!   a version is never changed (the table refuses it), restore appends a
//!   copy.
//! * A viewer sees a dashboard, and each of its versions, only when the
//!   space is visible to them and [`super::visible`] lets them see every
//!   model that any version names (B1): an old version must not show what
//!   the newest no longer does. Otherwise `404`, as for a missing one.
//! * A spec is valid only against the models its author may see, so
//!   nobody saves a tile they could not look at.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;
use ulb_bundle_bi_platform::semantic::Model;
use ulb_bundle_bi_platform::spec::{self as rules, Change, SpecError};

use super::{BiDashboard, BiDashboardVersion};
use crate::org::load_tree;
use crate::spaces::Space;

/// The key that lets an account save dashboards in the spaces of a team.
pub const EDIT: &str = "bi_platform.dashboards.edit";

/// Where a version comes from.
pub const ORIGINS: [&str; 4] = ["builder", "chat", "file", "restore"];

/// The origins an author names when saving; `file` and `restore` are set
/// by the platform.
pub const AUTHOR_ORIGINS: [&str; 2] = ["builder", "chat"];

/// Who saved a version; `None` when the viewer may not see them as a
/// person (RCH-02), the name `None` for a deleted account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Author {
    pub id: u64,
    pub name: Option<String>,
}

/// A version as the history shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionView {
    pub number: i32,
    pub origin: String,
    pub author: Option<Author>,
    /// RFC 3339.
    pub created_at: String,
}

/// A dashboard in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DashboardSummary {
    pub id: u64,
    pub space_id: u64,
    pub title: String,
    pub latest: i32,
    /// Imported from a reviewed file (#417): read-only, copy to edit.
    pub certified: bool,
    /// RFC 3339.
    pub updated_at: String,
}

/// One version of a dashboard with its spec.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DashboardView {
    pub id: u64,
    pub space_id: u64,
    pub title: String,
    pub latest: i32,
    pub version: VersionView,
    pub spec: Value,
    /// Whether the viewer may save a new version (never for a certified
    /// one) or, for a certified one, save a copy in its space.
    pub may_edit: bool,
    /// Imported from a reviewed file (#417): read-only, copy to edit.
    pub certified: bool,
}

/// The answer of a validation: the checked models or every refusal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Validation {
    pub valid: bool,
    pub errors: Vec<SpecErrorView>,
}

/// A refusal with its path, so a form or a model can point at it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpecErrorView {
    pub path: String,
    pub rule: String,
    pub message: String,
}

fn error_views(errors: &[SpecError]) -> Vec<SpecErrorView> {
    errors
        .iter()
        .map(|error| SpecErrorView {
            path: error.path.clone(),
            rule: error.rule.clone(),
            message: error.to_string(),
        })
        .collect()
}

/// The models `user_id` may use, by name.
async fn usable(user_id: u64) -> laravel::Result<BTreeMap<String, &'static Model>> {
    Ok(super::semantic::visible_models(user_id)
        .await?
        .into_iter()
        .map(|model| (model.name.clone(), model))
        .collect())
}

/// Checks `spec` against the models `user_id` may use.
///
/// # Errors
///
/// A database error.
pub async fn validate(user_id: u64, spec: &Value) -> laravel::Result<Validation> {
    let models = usable(user_id).await?;
    Ok(match rules::validate(spec, |name| models.get(name).copied()) {
        Ok(_) => Validation {
            valid: true,
            errors: Vec::new(),
        },
        Err(errors) => Validation {
            valid: false,
            errors: error_views(&errors),
        },
    })
}

/// `422` with every refusal unless `spec` is valid for `user_id`.
async fn require_valid(user_id: u64, spec: &Value) -> laravel::Result<rules::Spec> {
    let models = usable(user_id).await?;
    rules::validate(spec, |name| models.get(name).copied()).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        laravel::abort_with(422, lines.join("\n"))
    })
}

/// The models any version of `dashboard_id` names.
async fn models_of(dashboard_id: u64) -> laravel::Result<BTreeSet<String>> {
    let versions = BiDashboardVersion::query()
        .filter(BiDashboardVersion::dashboard_id.eq(dashboard_id))
        .get()
        .await?;
    Ok(versions
        .iter()
        .flat_map(|version| rules::models_named(&version.spec.0))
        .collect())
}

/// Whether `user_id` sees `dashboard`: its space, and every model of every
/// version.
async fn sees(
    user_id: u64,
    dashboard: &BiDashboard,
    models: &BTreeMap<String, &'static Model>,
) -> laravel::Result<bool> {
    if crate::spaces::find_visible(user_id, dashboard.space_id)
        .await?
        .is_none()
    {
        return Ok(false);
    }
    Ok(models_of(dashboard.id)
        .await?
        .iter()
        .all(|name| models.contains_key(name)))
}

/// The dashboard `dashboard_id` and its space for `user_id`; `404` when
/// missing or hidden.
///
/// # Errors
///
/// `404`; a database error.
pub async fn find(user_id: u64, dashboard_id: u64) -> laravel::Result<(BiDashboard, Space)> {
    let models = usable(user_id).await?;
    match BiDashboard::find(dashboard_id).await? {
        Some(dashboard) if sees(user_id, &dashboard, &models).await? => {
            let space = crate::spaces::require_visible(user_id, dashboard.space_id).await?;
            Ok((dashboard, space))
        }
        _ => Err(laravel::abort(404)),
    }
}

/// Whether `user_id` holds [`EDIT`] on the team of `space`.
///
/// # Errors
///
/// A database error.
pub async fn may_edit(user_id: u64, space: &Space) -> laravel::Result<bool> {
    let tree = load_tree().await?;
    Ok(crate::roles::actor(user_id).await?.holds(&tree, EDIT, space.team_id))
}

/// `403` for a certified dashboard: it changes only through its file
/// (#417); a person saves a copy.
fn require_uncertified(dashboard: &BiDashboard) -> laravel::Result<()> {
    match &dashboard.certified_path {
        Some(path) => Err(laravel::abort_with(
            403,
            format!("certified dashboard from bi/dashboards/{path}: change the file, or save a copy to edit"),
        )),
        None => Ok(()),
    }
}

async fn require_edit(user_id: u64, space: &Space) -> laravel::Result<()> {
    let tree = load_tree().await?;
    crate::roles::actor(user_id)
        .await?
        .require(&tree, EDIT, space.team_id)
        .map_err(|error| crate::roles::refused(&error))
}

async fn versions(dashboard_id: u64) -> laravel::Result<Vec<BiDashboardVersion>> {
    BiDashboardVersion::query()
        .filter(BiDashboardVersion::dashboard_id.eq(dashboard_id))
        .order_by(BiDashboardVersion::number)
        .get()
        .await
}

async fn version_views(viewer_id: u64, versions: &[BiDashboardVersion]) -> laravel::Result<Vec<VersionView>> {
    let authors: BTreeSet<u64> = versions.iter().map(|version| version.author_id).collect();
    let seen = crate::org::persons_seen_by(viewer_id, &authors).await?;
    let users = crate::models::User::query()
        .filter(crate::models::User::id.is_in(seen.iter().copied().collect::<Vec<_>>()))
        .get()
        .await?;
    Ok(versions
        .iter()
        .map(|version| VersionView {
            number: version.number,
            origin: version.origin.clone(),
            author: seen.contains(&version.author_id).then(|| Author {
                id: version.author_id,
                name: users
                    .iter()
                    .find(|user| user.id == version.author_id)
                    .map(|user| user.name.clone()),
            }),
            created_at: version.created_at.to_string(),
        })
        .collect())
}

/// The dashboards `user_id` sees, newest first; `space_id` narrows to one
/// space.
///
/// # Errors
///
/// A database error.
pub async fn index(user_id: u64, space_id: Option<u64>) -> laravel::Result<Vec<DashboardSummary>> {
    let models = usable(user_id).await?;
    let mut query = BiDashboard::query()
        .order_by(BiDashboard::updated_at.desc())
        .order_by(BiDashboard::id.desc());
    if let Some(space_id) = space_id {
        query = query.filter(BiDashboard::space_id.eq(space_id));
    }
    let mut shown = Vec::new();
    for dashboard in query.get().await? {
        if sees(user_id, &dashboard, &models).await? {
            let latest = versions(dashboard.id).await?.last().map_or(0, |version| version.number);
            shown.push(DashboardSummary {
                id: dashboard.id,
                space_id: dashboard.space_id,
                title: dashboard.title,
                latest,
                certified: dashboard.certified_path.is_some(),
                updated_at: dashboard.updated_at.to_string(),
            });
        }
    }
    Ok(shown)
}

/// Version `number` (default the latest) of `dashboard_id`.
///
/// # Errors
///
/// `404` for a missing or hidden dashboard or version; a database error.
pub async fn show(user_id: u64, dashboard_id: u64, number: Option<i32>) -> laravel::Result<DashboardView> {
    let (dashboard, space) = find(user_id, dashboard_id).await?;
    let all = versions(dashboard.id).await?;
    let latest = all.last().map_or(0, |version| version.number);
    let wanted = number.unwrap_or(latest);
    let version = all
        .into_iter()
        .find(|version| version.number == wanted)
        .ok_or_else(|| laravel::abort(404))?;
    let view = version_views(user_id, std::slice::from_ref(&version)).await?.remove(0);
    Ok(DashboardView {
        id: dashboard.id,
        space_id: dashboard.space_id,
        title: dashboard.title,
        latest,
        version: view,
        spec: version.spec.0,
        may_edit: may_edit(user_id, &space).await?,
        certified: dashboard.certified_path.is_some(),
    })
}

/// Every version of `dashboard_id`, oldest first.
///
/// # Errors
///
/// `404`; a database error.
pub async fn history(user_id: u64, dashboard_id: u64) -> laravel::Result<Vec<VersionView>> {
    let (dashboard, _) = find(user_id, dashboard_id).await?;
    version_views(user_id, &versions(dashboard.id).await?).await
}

/// What changed from version `from` to version `to`.
///
/// # Errors
///
/// `404` for a missing or hidden dashboard or version; a database error.
pub async fn diff(user_id: u64, dashboard_id: u64, from: i32, to: i32) -> laravel::Result<Vec<Change>> {
    let (dashboard, _) = find(user_id, dashboard_id).await?;
    let all = versions(dashboard.id).await?;
    let spec = |number: i32| {
        all.iter()
            .find(|version| version.number == number)
            .map(|version| &version.spec.0)
            .ok_or_else(|| laravel::abort(404))
    };
    Ok(rules::diff(spec(from)?, spec(to)?))
}

fn origin_of(origin: &str, allowed: &[&str]) -> laravel::Result<String> {
    if allowed.contains(&origin) {
        Ok(origin.to_owned())
    } else {
        Err(laravel::abort_with(
            422,
            format!("origin: one of {}", allowed.join(", ")),
        ))
    }
}

/// Appends `spec` as the next version; `409` when `base` is given and is
/// no longer the latest, or when another save took the number.
async fn append(
    dashboard: &BiDashboard,
    spec: &Value,
    title: &str,
    author: u64,
    origin: &str,
    base: Option<i32>,
) -> laravel::Result<i32> {
    let text = serde_json::to_string(spec).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    let (id, base) = (dashboard.id, base.unwrap_or(-1));
    laravel::db::transaction(async |_| {
        let number: Option<i32> = laravel::db::query!(
            "INSERT INTO bi_dashboard_versions (dashboard_id, number, spec, author_id, origin, created_at)
             SELECT {id}, coalesce(max(number), 0) + 1, CAST({text} AS jsonb), {author}, {origin}, {now}
               FROM bi_dashboard_versions WHERE dashboard_id = {id}
             HAVING {base} < 0 OR coalesce(max(number), 0) = {base}
             ON CONFLICT (dashboard_id, number) DO NOTHING
             RETURNING number"
        )
        .scalar()
        .await?;
        let number = number.ok_or_else(|| {
            laravel::abort_with(
                409,
                "another version was saved meanwhile; load the latest and save again",
            )
        })?;
        laravel::db::query!("UPDATE bi_dashboards SET title = {title}, updated_at = {now} WHERE id = {id}")
            .statement()
            .await?;
        Ok::<_, laravel::Error>(number)
    })
    .await
}

/// Creates a dashboard in `space_id` with `spec` as version 1.
///
/// # Errors
///
/// `404` for a hidden space, `403` without [`EDIT`], `422` for a spec or
/// origin the rules refuse; a database error.
pub async fn store(user_id: u64, space_id: u64, spec: &Value, origin: &str) -> laravel::Result<DashboardView> {
    let space = crate::spaces::require_visible(user_id, space_id).await?;
    require_edit(user_id, &space).await?;
    let origin = origin_of(origin, &AUTHOR_ORIGINS)?;
    let checked = require_valid(user_id, spec).await?;
    let dashboard = laravel::model::create!(BiDashboard {
        space_id: space.id,
        title: checked.title.as_str(),
        created_by: user_id
    })
    .await?;
    let number = append(&dashboard, spec, &checked.title, user_id, &origin, Some(0)).await?;
    saved_view(user_id, &dashboard, &checked.title, number).await
}

/// Saves `spec` as the next version of `dashboard_id`; `base` is the
/// version the author started from.
///
/// # Errors
///
/// `404`, `403`, `409`, `422`; a database error.
pub async fn save(
    user_id: u64,
    dashboard_id: u64,
    spec: &Value,
    origin: &str,
    base: Option<i32>,
) -> laravel::Result<DashboardView> {
    let (dashboard, space) = find(user_id, dashboard_id).await?;
    require_edit(user_id, &space).await?;
    require_uncertified(&dashboard)?;
    let origin = origin_of(origin, &AUTHOR_ORIGINS)?;
    let checked = require_valid(user_id, spec).await?;
    let number = append(&dashboard, spec, &checked.title, user_id, &origin, base).await?;
    saved_view(user_id, &dashboard, &checked.title, number).await
}

/// The view of version `number` that `user_id` just saved: the gate
/// already passed (space seen, edit key, every model usable), so it is
/// not run a second time (server time of a save, scenario budget).
async fn saved_view(user_id: u64, dashboard: &BiDashboard, title: &str, number: i32) -> laravel::Result<DashboardView> {
    let version = BiDashboardVersion::query()
        .filter(BiDashboardVersion::dashboard_id.eq(dashboard.id))
        .filter(BiDashboardVersion::number.eq(number))
        .first()
        .await?
        .ok_or_else(|| laravel::abort(404))?;
    let view = version_views(user_id, std::slice::from_ref(&version)).await?.remove(0);
    Ok(DashboardView {
        id: dashboard.id,
        space_id: dashboard.space_id,
        title: title.to_owned(),
        latest: number,
        version: view,
        spec: version.spec.0,
        may_edit: true,
        certified: false,
    })
}

/// Appends a copy of version `number` as the newest; it must still be
/// valid for the author.
///
/// # Errors
///
/// `404`, `403`, `422`; a database error.
pub async fn restore(user_id: u64, dashboard_id: u64, number: i32) -> laravel::Result<DashboardView> {
    let (dashboard, space) = find(user_id, dashboard_id).await?;
    require_edit(user_id, &space).await?;
    require_uncertified(&dashboard)?;
    let old = versions(dashboard.id)
        .await?
        .into_iter()
        .find(|version| version.number == number)
        .ok_or_else(|| laravel::abort(404))?;
    let checked = require_valid(user_id, &old.spec.0).await?;
    append(&dashboard, &old.spec.0, &checked.title, user_id, "restore", None).await?;
    show(user_id, dashboard.id, None).await
}

/// What an import did with one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Imported {
    Created,
    /// The file changed: a new version with origin `file`.
    Updated,
    Unchanged,
}

/// Imports `spec` as a new dashboard in `space_id` by the platform itself
/// (demo set, certified files #417): checked against every model of the
/// build, saved with `origin` (`file`) in the name of `author_id`.
///
/// # Errors
///
/// `422` for a spec the rules refuse; a database error.
pub async fn import(space_id: u64, spec: &Value, author_id: u64, origin: &str) -> laravel::Result<u64> {
    let origin = origin_of(origin, &ORIGINS)?;
    let models = super::semantic::all();
    let checked = rules::validate(spec, |name| models.iter().find(|model| model.name == name)).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        laravel::abort_with(422, lines.join("\n"))
    })?;
    let dashboard = laravel::model::create!(BiDashboard {
        space_id: space_id,
        title: checked.title.as_str(),
        created_by: author_id
    })
    .await?;
    append(&dashboard, spec, &checked.title, author_id, &origin, Some(0)).await?;
    Ok(dashboard.id)
}

/// Imports the certified file `path` with `spec` into `space_id` by the
/// platform itself (demo set, `bi:dashboards:import`, #417): checked
/// against every model of the build, saved with origin `file` in the name
/// of `author_id`. A file imported before gets a new version only when its
/// spec changed.
///
/// # Errors
///
/// `422` for a spec the rules refuse; a database error.
pub async fn import_file(space_id: u64, path: &str, spec: &Value, author_id: u64) -> laravel::Result<(u64, Imported)> {
    let models = super::semantic::all();
    let checked = rules::validate(spec, |name| models.iter().find(|model| model.name == name)).map_err(|errors| {
        let lines: Vec<String> = errors.iter().map(ToString::to_string).collect();
        laravel::abort_with(422, format!("bi/dashboards/{path}: {}", lines.join("; ")))
    })?;
    if let Some(dashboard) = BiDashboard::first_where(BiDashboard::certified_path.eq(path)).await? {
        let latest = versions(dashboard.id).await?.pop();
        if latest.as_ref().is_some_and(|version| version.spec.0 == *spec) {
            return Ok((dashboard.id, Imported::Unchanged));
        }
        append(&dashboard, spec, &checked.title, author_id, "file", None).await?;
        return Ok((dashboard.id, Imported::Updated));
    }
    let dashboard = laravel::model::create!(BiDashboard {
        space_id: space_id,
        title: checked.title.as_str(),
        created_by: author_id,
        certified_path: Some(path)
    })
    .await?;
    append(&dashboard, spec, &checked.title, author_id, "file", Some(0)).await?;
    Ok((dashboard.id, Imported::Created))
}
