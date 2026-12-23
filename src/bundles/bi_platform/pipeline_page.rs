//! The pages of the pipeline editor (#422, PIPE-01, PIPE-12,
//! `okf/architecture/bi-pipeline-editor.md`): `/bi/pipelines/{key}` and
//! `/bi/new-pipeline`, and what `/bi` lists of the pipelines. They read
//! with the same functions as the commands.

use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde::Serialize;
use ulb_bundle_bi_platform::pipeline::Spec;
use ulb_core::org::OrgTree;
use ulb_core::org::roles::Actor;
use ulb_core::zone::data_access::may_view;

use super::{AUTHOR, DEPLOY, PYTHON, VIEW, actor_holding, readable, spec_of, visible};
use crate::bundles::software_catalog::{data_class, entities, meta};
use crate::models::User;
use crate::registry::{Call, SpaceFuture};
use crate::zones::ZONE;

/// Pipelines live in no space; the page answers `404` itself.
pub fn no_space(_call: &Call) -> SpaceFuture<'_> {
    Box::pin(async { Ok(None) })
}

/// A pipeline on the overview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PipelineEntry {
    pub key: String,
    pub title: String,
    pub version: i64,
}

/// The pipelines `user_id` sees, and whether they may start a new one.
///
/// # Errors
///
/// A database error.
pub async fn overview(user_id: u64) -> laravel::Result<(Vec<PipelineEntry>, bool)> {
    let (actor, tree, holds) = actor_holding(user_id, &[VIEW, AUTHOR, DEPLOY]).await?;
    if !holds {
        return Ok((Vec::new(), false));
    }
    let author = tree.root().is_some_and(|root| actor.holds(&tree, AUTHOR, root));
    // Without the files and specs of every version, which an index loads;
    // the sources of all versions decide who sees a pipeline.
    let rows: Vec<(String, String, i64, String)> = laravel::db::query!(
        "SELECT p.key, p.title, max(v.number) AS version, jsonb_agg(v.sources)::text AS sources
         FROM bi_pipelines p JOIN bi_pipeline_versions v ON v.pipeline_id = p.id
         GROUP BY p.id ORDER BY p.key"
    )
    .select_as()
    .await?;
    let mut entries = Vec::new();
    for (key, title, version, sources) in rows {
        let versions: Vec<Vec<String>> =
            serde_json::from_str(&sources).map_err(|error| laravel::abort_with(500, error.to_string()))?;
        let mut sources = versions.concat();
        sources.sort_unstable();
        sources.dedup();
        if visible(&actor, &tree, &sources).await? {
            entries.push(PipelineEntry { key, title, version });
        }
    }
    Ok((entries, author))
}

/// The latest version of a pipeline, as the editor starts from it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Edited {
    key: String,
    title: String,
    version: i64,
    spec: Spec,
    file: String,
    git_linked: bool,
}

/// The catalog services whose data `actor` may load, sorted (E2).
async fn services(actor: &Actor, tree: &OrgTree) -> laravel::Result<Vec<String>> {
    let values = meta::all_values().await?;
    let none = serde_json::Map::new();
    let mut shown = Vec::new();
    for entity in entities().await?.into_iter().filter(|entity| entity.kind.is_some()) {
        let reference = entity.reference.to_string();
        let source = data_class::source_in(values.get(&reference).unwrap_or(&none), tree)?;
        if may_view(actor, tree, ZONE, &[source]) {
            shown.push(reference);
        }
    }
    shown.sort_unstable();
    Ok(shown)
}

async fn editor(user_id: u64, pipeline: Option<Edited>) -> laravel::Result<Page> {
    let (actor, tree, author) = actor_holding(user_id, &[AUTHOR]).await?;
    let python = author && tree.root().is_some_and(|root| actor.holds(&tree, PYTHON, root));
    let services = if author {
        services(&actor, &tree).await?
    } else {
        Vec::new()
    };
    Ok(inertia::render(
        "bi/PipelineEditor",
        props! {
            pipeline => pipeline,
            mayAuthor => author,
            mayPython => python,
            services => services,
        },
    ))
}

/// `GET /bi/new-pipeline`: an empty pipeline; `403` without [`AUTHOR`].
///
/// # Errors
///
/// `403`; a database error.
pub async fn create(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let (_, _, author) = actor_holding(user.id, &[AUTHOR]).await?;
    if !author {
        return Err(laravel::abort(403));
    }
    editor(user.id, None).await
}

/// `GET /bi/pipelines/{key}`: the latest version; `404` when missing or
/// hidden.
///
/// # Errors
///
/// `404`; a database error.
pub async fn edit(Authenticated(user): Authenticated<User>, Params(key): Params<String>) -> laravel::Result<Page> {
    let (pipeline, mut versions, _) = readable(user.id, &key).await?;
    let latest = versions.pop().or_abort(404)?;
    let spec = spec_of(&latest)?;
    let edited = Edited {
        key: pipeline.key,
        title: pipeline.title,
        version: latest.number,
        spec,
        file: latest.text,
        git_linked: pipeline.git_path.is_some(),
    };
    editor(user.id, Some(edited)).await
}
