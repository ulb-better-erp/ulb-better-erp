//! Pipelines of the warehouse and their versions (#421, PIPE-03, PIPE-09,
//! PIPE-10, `okf/architecture/bi-pipelines.md`).
//!
//! * **See a pipeline:** [`VIEW`] (or [`AUTHOR`], [`DEPLOY`]) on the root, and
//!   [`visible`](super::visible) over the source services of every version:
//!   an old version can name a service a newer one dropped, and its file is
//!   still readable. Hidden and missing pipelines answer the same `404`;
//!   lists leave hidden ones out without a count.
//! * **Save a version:** [`AUTHOR`] on the root and the clearance for the
//!   class of every source service of the new file (P2), and the pipeline
//!   must be visible to the author already. The file is parsed and
//!   validated by `ulb_pipeline`, never run (PIPE-08), and stored in its
//!   canonical form.
//! * **Python nodes:** saving a version that holds one also needs
//!   [`PYTHON`] on the root.
//! * Versions are never changed or deleted (PIPE-10): the table refuses it.
//!   A restore saves an old version's file again as the next version; a
//!   diff lists what changed between two versions.

use serde::Serialize;
use serde_json::Value;
use ulb_bundle_bi_platform::pipeline::{self, Spec};
use ulb_bundle_bi_platform::{MAX_PIPELINES, MAX_VERSIONS, pipeline_sources};
use ulb_core::InformationClass;
use ulb_core::org::OrgTree;
use ulb_core::org::roles::Actor;
use ulb_core::zone::data_access as access;

use super::deploy::DEPLOY;
use super::{BiPipeline, BiPipelineVersion, visible};
use crate::bundles::software_catalog::data_class;
use crate::org::load_tree;

// Secrets of imports (PIPE-16) live beside the pipelines that will name
// them, declared here so the slice leaves the bundle's `mod.rs` alone.
// The editor (#422): the draft check and the pages.
#[path = "drafts.rs"]
pub mod drafts;
#[path = "pipeline_page.rs"]
pub mod page;
#[path = "secret_commands.rs"]
mod secret_commands;
#[path = "secrets.rs"]
pub mod secrets;
// A source bound to the command its path names (#604), declared here too.
#[path = "sources.rs"]
pub mod sources;

/// The key that lets an account see pipelines (on the root).
pub const VIEW: &str = "bi_platform.pipelines.view";

/// The key that lets an account save versions of pipelines (on the root).
pub const AUTHOR: &str = "bi_platform.pipelines.author";

/// The key that lets an author save versions with Python nodes (on the
/// root), in addition to [`AUTHOR`].
pub const PYTHON: &str = "bi_platform.pipelines.python";

/// A pipeline as a viewer sees it in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PipelineView {
    pub key: String,
    pub title: String,
    /// The number of the latest version.
    pub version: i64,
    pub schedule: Option<String>,
    /// The catalog services of the latest version's source nodes.
    pub sources: Vec<String>,
    /// The highest data class of those services, such as `V2`.
    pub class: String,
}

/// The file of one version.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PipelineFile {
    pub key: String,
    pub version: i64,
    /// The canonical Python file.
    pub file: String,
    /// The spec `ulb-pipeline/1` the platform reads.
    pub spec: Value,
}

/// One entry of the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionView {
    pub number: i64,
    pub title: String,
    pub created_by: u64,
    /// Unix seconds.
    pub saved_at: i64,
}

/// The changes between two versions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiffView {
    pub key: String,
    pub from: i64,
    pub to: i64,
    pub changes: Vec<pipeline::Change>,
}

/// The actor and the tree, with `key` required on the root.
async fn actor_holding(user_id: u64, keys: &[&str]) -> laravel::Result<(Actor, OrgTree, bool)> {
    let tree = load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    let holds = tree
        .root()
        .is_some_and(|root| keys.iter().any(|key| actor.holds(&tree, key, root)));
    Ok((actor, tree, holds))
}

async fn versions_of(pipeline: &BiPipeline) -> laravel::Result<Vec<BiPipelineVersion>> {
    BiPipelineVersion::query()
        .filter(BiPipelineVersion::pipeline_id.eq(pipeline.id))
        .order_by(BiPipelineVersion::number)
        .get()
        .await
}

/// Whether every version's sources are visible to `actor`.
async fn sees_all(actor: &Actor, tree: &OrgTree, versions: &[BiPipelineVersion]) -> laravel::Result<bool> {
    let mut all: Vec<String> = versions
        .iter()
        .flat_map(|version| version.sources.0.iter().cloned())
        .collect();
    all.sort_unstable();
    all.dedup();
    visible(actor, tree, &all).await
}

/// The pipeline `key` with its versions, oldest first; `404` when it is
/// missing, or hidden from `user_id`.
async fn readable(user_id: u64, key: &str) -> laravel::Result<(BiPipeline, Vec<BiPipelineVersion>, OrgTree)> {
    let (actor, tree, holds) = actor_holding(user_id, &[VIEW, AUTHOR, DEPLOY]).await?;
    if !holds {
        return Err(laravel::abort(404));
    }
    let Some(pipeline) = BiPipeline::first_where(BiPipeline::key.eq(key)).await? else {
        return Err(laravel::abort(404));
    };
    let versions = versions_of(&pipeline).await?;
    if versions.is_empty() || !sees_all(&actor, &tree, &versions).await? {
        return Err(laravel::abort(404));
    }
    Ok((pipeline, versions, tree))
}

/// The class of `version`: the highest of its services and of the floors
/// of its source paths (#604); V4 when a service is unknown. A version
/// failing today's rules never runs: its services alone name its class.
async fn class_of(sources: &[String], version: &BiPipelineVersion, tree: &OrgTree) -> laravel::Result<String> {
    let mut classed = Vec::with_capacity(sources.len());
    for reference in sources {
        classed.push(data_class::source(reference, tree).await?);
    }
    let floor = match stored_spec(version) {
        Ok(spec) => sources::Floors::of(std::slice::from_ref(&spec)).await?.highest(&spec),
        Err(_) => None,
    };
    Ok(access::dataset_class(&classed)
        .map_or(InformationClass::V4, |class| class.max(floor.unwrap_or(class)))
        .label()
        .to_owned())
}

async fn view(pipeline: &BiPipeline, latest: &BiPipelineVersion, tree: &OrgTree) -> laravel::Result<PipelineView> {
    let schedule = latest.spec.0.get("schedule").and_then(Value::as_str).map(str::to_owned);
    Ok(PipelineView {
        key: pipeline.key.clone(),
        title: pipeline.title.clone(),
        version: latest.number,
        schedule,
        sources: latest.sources.0.clone(),
        class: class_of(&latest.sources.0, latest, tree).await?,
    })
}

/// The pipelines `user_id` may see, by key.
///
/// # Errors
///
/// A database error.
pub async fn index(user_id: u64) -> laravel::Result<Vec<PipelineView>> {
    let (actor, tree, holds) = actor_holding(user_id, &[VIEW, AUTHOR, DEPLOY]).await?;
    let mut shown = Vec::new();
    if !holds {
        return Ok(shown);
    }
    for pipeline in BiPipeline::query().order_by(BiPipeline::key).get().await? {
        let versions = versions_of(&pipeline).await?;
        if let Some(latest) = versions.last()
            && sees_all(&actor, &tree, &versions).await?
        {
            shown.push(view(&pipeline, latest, &tree).await?);
        }
    }
    Ok(shown)
}

/// The pipeline `key` as in a list; `404` when missing or hidden.
///
/// # Errors
///
/// `404`; a database error.
pub async fn show(user_id: u64, key: &str) -> laravel::Result<PipelineView> {
    let (pipeline, versions, tree) = readable(user_id, key).await?;
    let latest = versions.last().ok_or_else(|| laravel::abort(404))?;
    view(&pipeline, latest, &tree).await
}

/// The file of version `number` (the latest when `None`); `404` when the
/// pipeline or the version is missing or hidden.
///
/// # Errors
///
/// `404`; a database error.
pub async fn export(user_id: u64, key: &str, number: Option<i64>) -> laravel::Result<PipelineFile> {
    let (pipeline, versions, _) = readable(user_id, key).await?;
    let version = match number {
        Some(number) => versions.iter().find(|version| version.number == number),
        None => versions.last(),
    }
    .ok_or_else(|| laravel::abort(404))?;
    Ok(PipelineFile {
        key: pipeline.key,
        version: version.number,
        file: version.text.clone(),
        spec: version.spec.0.clone(),
    })
}

/// The history of `key`, newest first; `404` when missing or hidden.
///
/// # Errors
///
/// `404`; a database error.
pub async fn versions(user_id: u64, key: &str) -> laravel::Result<Vec<VersionView>> {
    let (_, versions, _) = readable(user_id, key).await?;
    Ok(versions
        .iter()
        .rev()
        .map(|version| VersionView {
            number: version.number,
            title: version
                .spec
                .0
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            created_by: version.created_by,
            saved_at: version.saved_at.as_second(),
        })
        .collect())
}

/// The problems of a refused file, as one `422` message: `line N: reason`.
fn refused(problems: &[pipeline::Problem]) -> laravel::Error {
    let lines: Vec<String> = problems.iter().map(ToString::to_string).collect();
    laravel::abort_with(422, lines.join("\n"))
}

/// A file that passed every check of an import: what [`save`] stores.
#[derive(Debug, Clone)]
pub struct Checked {
    pub spec: Spec,
    /// The catalog services of the source nodes.
    pub sources: Vec<String>,
    /// The pipeline's `git_path` when it exists already.
    pub git_path: Option<String>,
}

/// Reads and checks `text` as `user_id` would save it, without saving.
/// Needs [`AUTHOR`] on the root and the clearance for every source service
/// (P2); an existing pipeline must be visible to the author. `404` hides a
/// pipeline the author may not see; `422` lists the file's problems with
/// their lines.
///
/// # Errors
///
/// `403`, `404`, `422`; a database error.
pub async fn check(user_id: u64, text: &str) -> laravel::Result<Checked> {
    let (actor, tree, holds) = actor_holding(user_id, &[AUTHOR]).await?;
    if !holds {
        return Err(laravel::abort_with(
            403,
            format!("saving a pipeline needs {AUTHOR} on the root"),
        ));
    }
    let spec = pipeline::parse(text).map_err(|problems| refused(&problems))?;
    let sources = savable(&actor, &tree, &spec).await?;
    bound(&spec)?;
    let mut git_path = None;
    if let Some(existing) = BiPipeline::first_where(BiPipeline::key.eq(spec.key.as_str())).await? {
        let versions = versions_of(&existing).await?;
        if !sees_all(&actor, &tree, &versions).await? {
            return Err(laravel::abort(404));
        }
        git_path = existing.git_path;
    }
    Ok(Checked {
        spec,
        sources,
        git_path,
    })
}

/// The source services of `spec` when `actor`, who holds [`AUTHOR`], may
/// save it: [`PYTHON`] for a Python node and the clearance for every source
/// service (P2).
async fn savable(actor: &Actor, tree: &OrgTree, spec: &Spec) -> laravel::Result<Vec<String>> {
    python_allowed(actor, tree, spec)?;
    let sources = pipeline_sources(spec);
    if !visible(actor, tree, &sources).await? {
        return Err(laravel::abort_with(
            403,
            "a source service of this pipeline is above your clearance, or not in the catalog",
        ));
    }
    Ok(sources)
}

/// Whether the latest version of the pipeline of `spec` is `spec`'s
/// canonical file and the pipeline is linked to `git_path` already: a Git
/// import of the same file adds no version (#424).
///
/// # Errors
///
/// A database error.
pub async fn is_current(spec: &Spec, git_path: &str) -> laravel::Result<bool> {
    let Some(pipeline) = BiPipeline::first_where(BiPipeline::key.eq(spec.key.as_str())).await? else {
        return Ok(false);
    };
    if pipeline.git_path.as_deref() != Some(git_path) {
        return Ok(false);
    }
    let versions = versions_of(&pipeline).await?;
    Ok(versions
        .last()
        .is_some_and(|latest| latest.text == pipeline::write(spec)))
}

/// `409` for a Git-linked pipeline: its versions come from the repository.
fn git_linked() -> laravel::Error {
    laravel::abort_with(
        409,
        "this pipeline is linked to a Git repository: its versions come from there; \
         propose the change with bi_platform.pipelines.propose, a merge request",
    )
}

/// Reads, checks and saves `text` as the next version of the pipeline its
/// header names (see [`check`]); `409` when the pipeline is Git-linked
/// (change it with `bi_platform.pipelines.propose`), the limits are
/// reached, or the latest version is not `base` (`0`: the pipeline is new;
/// `None`: any), so two authors never hide each other's change (#422).
///
/// # Errors
///
/// `403`, `404`, `409`, `422`; a database error.
pub async fn import_on(user_id: u64, text: &str, base: Option<i64>) -> laravel::Result<PipelineFile> {
    let checked = check(user_id, text).await?;
    if checked.git_path.is_some() {
        return Err(git_linked());
    }
    save_on(user_id, &checked.spec, &checked.sources, None, base).await
}

/// [`import_on`] any latest version.
///
/// # Errors
///
/// `403`, `404`, `409`, `422`; a database error.
pub async fn import(user_id: u64, text: &str) -> laravel::Result<PipelineFile> {
    import_on(user_id, text, None).await
}

/// `403` when `spec` holds a Python node and `actor` lacks [`PYTHON`] on
/// the root.
fn python_allowed(actor: &Actor, tree: &OrgTree, spec: &Spec) -> laravel::Result<()> {
    let python = spec
        .nodes
        .iter()
        .any(|node| matches!(node.kind, pipeline::Kind::Python { .. }));
    let holds = tree.root().is_some_and(|root| actor.holds(tree, PYTHON, root));
    if python && !holds {
        return Err(laravel::abort_with(
            403,
            format!("a Python node needs {PYTHON} on the root"),
        ));
    }
    Ok(())
}

/// The version `number` of `versions`, or `404`.
fn numbered(versions: &[BiPipelineVersion], number: i64) -> laravel::Result<&BiPipelineVersion> {
    versions
        .iter()
        .find(|version| version.number == number)
        .ok_or_else(|| laravel::abort(404))
}

/// The spec stored with `version`, for display only (a diff): an old
/// version that today's rules refuse must stay readable for review.
fn spec_of(version: &BiPipelineVersion) -> laravel::Result<Spec> {
    serde_json::from_value(version.spec.0.clone()).map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// The spec stored with `version`, checked by today's rules (#866): the
/// one door for every use that deploys or runs a stored version. Versions
/// are append-only and outlive rule changes, so a check at save time is not
/// enough. `422` with the problems.
///
/// # Errors
///
/// `422` when the stored spec is no spec or fails [`pipeline::validate`].
pub(super) fn stored_spec(version: &BiPipelineVersion) -> laravel::Result<Spec> {
    let spec: Spec = serde_json::from_value(version.spec.0.clone()).map_err(|_| {
        laravel::abort_with(
            422,
            format!("version {} is no valid pipeline under today's rules", version.number),
        )
    })?;
    pipeline::validate(&spec).map_err(|problems| {
        let reasons: Vec<String> = problems.into_iter().map(|problem| problem.reason).collect();
        laravel::abort_with(
            422,
            format!("version {} fails today's rules: {}", version.number, reasons.join("; ")),
        )
    })?;
    let problems = sources::path_problems(&spec);
    if !problems.is_empty() {
        return Err(laravel::abort_with(
            422,
            format!(
                "version {} fails today's rules: {}",
                version.number,
                problems.join("; ")
            ),
        ));
    }
    Ok(spec)
}

/// `422` when a source of `spec` is not bound to a declared source command
/// (#604, [`sources`]).
///
/// # Errors
///
/// `422`.
pub(super) fn bound(spec: &Spec) -> laravel::Result<()> {
    let problems = sources::path_problems(spec);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(laravel::abort_with(422, problems.join("\n")))
    }
}

/// What changed from version `from` to version `to` (the latest when
/// `None`); `404` when the pipeline or a version is missing or hidden.
///
/// # Errors
///
/// `404`; a database error.
pub async fn diff(user_id: u64, key: &str, from: i64, to: Option<i64>) -> laravel::Result<DiffView> {
    let (pipeline, versions, _) = readable(user_id, key).await?;
    let old = numbered(&versions, from)?;
    let new = match to {
        Some(number) => numbered(&versions, number)?,
        None => versions.last().ok_or_else(|| laravel::abort(404))?,
    };
    Ok(DiffView {
        key: pipeline.key,
        from: old.number,
        to: new.number,
        changes: pipeline::diff(&spec_of(old)?, &spec_of(new)?),
    })
}

/// Saves the file of version `number` again as the next version (PIPE-10):
/// the history stays as it is. Needs [`AUTHOR`] like an import (`403`
/// first), the pipeline visible (`404`), [`PYTHON`] for a Python node, and
/// today's rules (`422`).
///
/// # Errors
///
/// `403`, `404`, `409`, `422`; a database error.
pub async fn restore(user_id: u64, key: &str, number: i64) -> laravel::Result<PipelineFile> {
    let (actor, tree, holds) = actor_holding(user_id, &[AUTHOR]).await?;
    if !holds {
        return Err(laravel::abort_with(
            403,
            format!("restoring a pipeline version needs {AUTHOR} on the root"),
        ));
    }
    let (pipeline, versions, _) = readable(user_id, key).await?;
    if pipeline.git_path.is_some() {
        return Err(git_linked());
    }
    let old = numbered(&versions, number)?;
    let spec = pipeline::parse(&old.text).map_err(|problems| refused(&problems))?;
    python_allowed(&actor, &tree, &spec)?;
    let sources = pipeline_sources(&spec);
    save(user_id, &spec, &sources).await
}

/// Stores `spec` as the next version, in one statement each for the
/// pipeline and the version, so two saves at once get two numbers or one
/// refusal, never the same number twice.
///
/// # Errors
///
/// `409`; a database error.
pub async fn save(user_id: u64, spec: &Spec, sources: &[String]) -> laravel::Result<PipelineFile> {
    save_linked(user_id, spec, sources, None).await
}

/// The file in the repository a version was imported from (#424).
#[derive(Debug, Clone, Copy)]
pub struct GitLink<'a> {
    /// The file's path in the repository.
    pub path: &'a str,
    /// The commit it was read at.
    pub commit: &'a str,
}

/// [`save`] with the link to the repository: the pipeline keeps the path,
/// the version the commit.
///
/// # Errors
///
/// `409`; a database error.
pub async fn save_linked(
    user_id: u64,
    spec: &Spec,
    sources: &[String],
    link: Option<GitLink<'_>>,
) -> laravel::Result<PipelineFile> {
    save_on(user_id, spec, sources, link, None).await
}

/// [`save_linked`], only when the latest version is `base`, if given (`0`:
/// no version yet). One transaction: a refused save leaves no title behind,
/// and the row of the pipeline makes saves at once wait for each other.
async fn save_on(
    user_id: u64,
    spec: &Spec,
    sources: &[String],
    link: Option<GitLink<'_>>,
    base: Option<i64>,
) -> laravel::Result<PipelineFile> {
    bound(spec)?;
    let file = pipeline::write(spec);
    let stored = serde_json::to_value(spec).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let number = laravel::db::transaction(async |_| {
        let id = store_pipeline(user_id, spec, link).await?;
        store_version(id, user_id, (&file, &stored, sources), link, base).await
    })
    .await?;
    Ok(PipelineFile {
        key: spec.key.clone(),
        version: number,
        file,
        spec: stored,
    })
}

/// The row of the pipeline, created or with its new title; its id.
async fn store_pipeline(user_id: u64, spec: &Spec, link: Option<GitLink<'_>>) -> laravel::Result<i64> {
    let now = laravel::now().timestamp();
    let (key, title) = (&spec.key, &spec.title);
    let git_path = link.map(|link| link.path);
    let pipelines = i64::try_from(MAX_PIPELINES).unwrap_or(i64::MAX);
    let id: Option<i64> = laravel::db::query!(
        "INSERT INTO bi_pipelines (key, title, git_path, created_by, created_at, updated_at)
         SELECT {key}, {title}, {git_path}, {user_id}, {now}, {now}
         WHERE EXISTS (SELECT 1 FROM bi_pipelines WHERE key = {key})
            OR (SELECT count(*) FROM bi_pipelines) < {pipelines}
         ON CONFLICT (key) DO UPDATE SET title = EXCLUDED.title, updated_at = EXCLUDED.updated_at,
            git_path = coalesce(EXCLUDED.git_path, bi_pipelines.git_path)
         RETURNING id"
    )
    .scalar()
    .await?;
    id.ok_or_else(|| laravel::abort_with(409, format!("the warehouse holds {MAX_PIPELINES} pipelines")))
}

/// The next version of pipeline `id` with `(file, spec, sources)`; its
/// number.
async fn store_version(
    id: i64,
    user_id: u64,
    (file, spec, sources): (&str, &Value, &[String]),
    link: Option<GitLink<'_>>,
    base: Option<i64>,
) -> laravel::Result<i64> {
    let json = spec.to_string();
    let sources = serde_json::to_string(sources).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    let git_commit = link.map(|link| link.commit);
    let versions = i64::try_from(MAX_VERSIONS).unwrap_or(i64::MAX);
    let number: Option<i64> = laravel::db::query!(
        "INSERT INTO bi_pipeline_versions (pipeline_id, number, text, spec, sources, git_commit, created_by, saved_at)
         SELECT {id}, coalesce(max(number), 0) + 1, {file}, CAST({json} AS jsonb),
                CAST({sources} AS jsonb), {git_commit}, {user_id}, {now}
         FROM bi_pipeline_versions WHERE pipeline_id = {id}
         HAVING count(*) < {versions}
            AND coalesce(max(number), 0) = coalesce({base}, max(number), 0)
         ON CONFLICT (pipeline_id, number) DO NOTHING
         RETURNING number"
    )
    .scalar()
    .await?;
    number.ok_or_else(|| {
        laravel::abort_with(
            409,
            format!("another version of this pipeline was saved meanwhile, or it holds {MAX_VERSIONS} versions"),
        )
    })
}
