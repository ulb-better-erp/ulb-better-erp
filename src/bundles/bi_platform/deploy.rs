//! Deploying pipeline versions (#376, PIPE-05, PIPE-10.2,
//! `okf/architecture/bi-pipelines.md`).
//!
//! * **Deploy:** a version reaches Airflow only when a second person deploys
//!   it (four eyes, P5): [`AUTHOR`] on the root, the pipeline visible to the
//!   deployer (the clearance for every source of every version), and not
//!   the version's own author. The deployed pipelines together must still
//!   form one graph: a node written by two pipelines (P8), an input no
//!   deployed pipeline writes, a service outside the catalog or class V4 is
//!   refused with `422`. Python nodes wait for the isolated runner (#423).
//! * **Deployed:** what the DAG factory reads: per deployed pipeline its
//!   version, spec and the table of every node, gold in the schema of its
//!   computed class. Only pipelines the caller may see are listed, so the
//!   technical account of Airflow gets what its clearance covers.
//! * Deployments are never changed or deleted: the latest one of a pipeline
//!   is its deployed version.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::Serialize;
use serde_json::Value;
use ulb_bundle_bi_platform::pipeline::{self, Kind, Layer, Spec};
use ulb_core::org::OrgTree;
use ulb_core::org::roles::Actor;
use ulb_core::zone::data_access as access;
use ulb_core::{Classified, InformationClass};

use super::pipelines::{AUTHOR, VIEW};
use super::{BiPipeline, BiPipelineVersion, visible};
use crate::bundles::software_catalog::data_class;
use crate::org::load_tree;

/// Lock of every deploy, so two deploys at once cannot both pass the graph
/// check with tables that clash.
const DEPLOY_LOCK: i64 = 376;

/// One deployment of a pipeline version (append-only).
#[model(table = "bi_pipeline_deployments")]
pub struct BiPipelineDeployment {
    pub id: u64,
    pub pipeline_id: u64,
    pub version_id: u64,
    pub deployed_by: u64,
    pub deployed_at: Timestamp,
}

/// A deployment names a version and an account id, never a person's data [D].
impl Classified for BiPipelineDeployment {
    const CLASS: InformationClass = InformationClass::V2;
}

/// The answer to a deploy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeploymentView {
    pub key: String,
    pub version: i64,
    pub deployed_by: u64,
    /// Unix seconds.
    pub deployed_at: i64,
}

/// Where a node writes: `bronze`, `silver` or the gold schema of its class.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Target {
    pub node: String,
    pub schema: String,
    pub table: String,
}

/// A deployed pipeline as the DAG factory reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Deployed {
    pub key: String,
    pub version: i64,
    pub spec: Value,
    /// The table of every node, in the spec's node order.
    pub targets: Vec<Target>,
}

/// One deployed version with its pipeline's key.
struct Current {
    key: String,
    pipeline_id: u64,
    version: BiPipelineVersion,
}

async fn actor_and_tree(user_id: u64) -> laravel::Result<(Actor, OrgTree)> {
    Ok((crate::roles::actor(user_id).await?, load_tree().await?))
}

fn holds(actor: &Actor, tree: &OrgTree, keys: &[&str]) -> bool {
    tree.root()
        .is_some_and(|root| keys.iter().any(|key| actor.holds(tree, key, root)))
}

/// The deployed version of every pipeline, by key.
async fn current() -> laravel::Result<Vec<Current>> {
    let mut latest: BTreeMap<u64, u64> = BTreeMap::new();
    for deployment in BiPipelineDeployment::query()
        .order_by(BiPipelineDeployment::id)
        .get()
        .await?
    {
        latest.insert(deployment.pipeline_id, deployment.version_id);
    }
    let mut found = Vec::with_capacity(latest.len());
    for (pipeline_id, version_id) in latest {
        let pipeline = BiPipeline::first_where(BiPipeline::id.eq(pipeline_id)).await?;
        let version = BiPipelineVersion::first_where(BiPipelineVersion::id.eq(version_id)).await?;
        if let (Some(pipeline), Some(version)) = (pipeline, version) {
            found.push(Current {
                key: pipeline.key,
                pipeline_id,
                version,
            });
        }
    }
    found.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(found)
}

fn spec_of(version: &BiPipelineVersion) -> laravel::Result<Spec> {
    serde_json::from_value(version.spec.0.clone()).map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// The data class of every catalog service the specs read; a service
/// missing from the catalog counts as V2 of the root (#370).
async fn classes_of(specs: &[Spec], tree: &OrgTree) -> laravel::Result<BTreeMap<String, InformationClass>> {
    let mut classes = BTreeMap::new();
    for spec in specs {
        for service in ulb_bundle_bi_platform::pipeline_sources(spec) {
            if let Entry::Vacant(entry) = classes.entry(service) {
                let source = data_class::source(entry.key(), tree).await?;
                entry.insert(access::dataset_class(&[source]).unwrap_or(InformationClass::V4));
            }
        }
    }
    Ok(classes)
}

/// The table of every node of `specs`, or the problems of the graph.
fn targets(specs: &[Spec], classes: &BTreeMap<String, InformationClass>) -> Result<Vec<Vec<Target>>, String> {
    let lineages = pipeline::classes(specs, |service| classes.get(&service.to_lowercase()).copied())
        .map_err(|problems| problems.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n"))?;
    Ok(specs
        .iter()
        .map(|spec| {
            spec.nodes
                .iter()
                .map(|node| Target {
                    node: node.name.clone(),
                    schema: match node.kind.layer() {
                        Layer::Bronze => "bronze".to_owned(),
                        Layer::Silver => "silver".to_owned(),
                        Layer::Gold => pipeline::schema(lineages[&node.name].class),
                    },
                    table: node.table().to_owned(),
                })
                .collect()
        })
        .collect())
}

/// Deploys version `number` of `key` (the latest when `None`) by a second
/// person. `404` when the pipeline or the version is missing or hidden;
/// `403` without [`AUTHOR`] or for the version's own author; `422` when
/// the deployed pipelines would no longer form one graph.
///
/// # Errors
///
/// `403`, `404`, `422`; a database error.
pub async fn deploy(user_id: u64, key: &str, number: Option<i64>) -> laravel::Result<DeploymentView> {
    let (actor, tree) = actor_and_tree(user_id).await?;
    if !holds(&actor, &tree, &[AUTHOR]) {
        return Err(laravel::abort_with(
            403,
            format!("deploying a pipeline needs {AUTHOR} on the root"),
        ));
    }
    let (pipeline, version) = deployable(&actor, &tree, key, number).await?;
    if version.created_by == user_id {
        return Err(laravel::abort_with(
            403,
            "a version is deployed by a second person, not by its author (four eyes)",
        ));
    }
    let spec = spec_of(&version)?;
    if spec.nodes.iter().any(|node| matches!(node.kind, Kind::Python { .. })) {
        return Err(laravel::abort_with(
            422,
            "Python nodes run only in the isolated runner, which is not there yet (#423)",
        ));
    }
    locked(async || {
        let mut specs: Vec<Spec> = current()
            .await?
            .iter()
            .filter(|deployed| deployed.pipeline_id != pipeline.id)
            .map(|deployed| spec_of(&deployed.version))
            .collect::<laravel::Result<_>>()?;
        specs.push(spec);
        let classes = classes_of(&specs, &tree).await?;
        targets(&specs, &classes).map_err(|problems| laravel::abort_with(422, problems))?;
        record(pipeline.id, &version, user_id).await
    })
    .await
    .map(|deployed_at| DeploymentView {
        key: pipeline.key.clone(),
        version: version.number,
        deployed_by: user_id,
        deployed_at,
    })
}

/// The pipeline and the version to deploy, if the actor may see them.
async fn deployable(
    actor: &Actor,
    tree: &OrgTree,
    key: &str,
    number: Option<i64>,
) -> laravel::Result<(BiPipeline, BiPipelineVersion)> {
    let Some(pipeline) = BiPipeline::first_where(BiPipeline::key.eq(key)).await? else {
        return Err(laravel::abort(404));
    };
    let versions = BiPipelineVersion::query()
        .filter(BiPipelineVersion::pipeline_id.eq(pipeline.id))
        .order_by(BiPipelineVersion::number)
        .get()
        .await?;
    let mut sources: Vec<String> = versions.iter().flat_map(|v| v.sources.0.iter().cloned()).collect();
    sources.sort_unstable();
    sources.dedup();
    if versions.is_empty() || !visible(actor, tree, &sources).await? {
        return Err(laravel::abort(404));
    }
    let version = match number {
        Some(number) => versions.into_iter().find(|version| version.number == number),
        None => versions.into_iter().last(),
    }
    .ok_or_else(|| laravel::abort(404))?;
    Ok((pipeline, version))
}

async fn locked<T: Send>(change: impl AsyncFnOnce() -> laravel::Result<T> + Send) -> laravel::Result<T> {
    let key = DEPLOY_LOCK;
    db::transaction(async |tx| {
        db::query!(tx, "SELECT pg_advisory_xact_lock({key})")
            .statement()
            .await?;
        change().await
    })
    .await
}

/// Stores the deployment; returns its time in Unix seconds. The demo set
/// calls it too, so the checks stay in [`deploy`].
///
/// # Errors
///
/// A database error.
pub async fn record(pipeline_id: u64, version: &BiPipelineVersion, user_id: u64) -> laravel::Result<i64> {
    let now = laravel::now().timestamp();
    let version_id = version.id;
    db::query!(
        "INSERT INTO bi_pipeline_deployments (pipeline_id, version_id, deployed_by, deployed_at)
         VALUES ({pipeline_id}, {version_id}, {user_id}, {now})"
    )
    .statement()
    .await?;
    Ok(now.as_second())
}

/// The deployed pipelines the caller may see, by key, with the table of
/// every node: what the DAG factory runs. Needs [`VIEW`] or [`AUTHOR`] on
/// the root; a pipeline is listed only when the caller may see every
/// source of every version, as everywhere else.
///
/// # Errors
///
/// `422` when the deployed graph no longer resolves (a service lost from
/// the catalog); a database error.
pub async fn deployed(user_id: u64) -> laravel::Result<Vec<Deployed>> {
    let (actor, tree) = actor_and_tree(user_id).await?;
    if !holds(&actor, &tree, &[VIEW, AUTHOR]) {
        return Ok(Vec::new());
    }
    let all = current().await?;
    let specs: Vec<Spec> = all
        .iter()
        .map(|c| spec_of(&c.version))
        .collect::<laravel::Result<_>>()?;
    let classes = classes_of(&specs, &tree).await?;
    let targets = targets(&specs, &classes).map_err(|problems| laravel::abort_with(422, problems))?;
    let mut shown = Vec::new();
    for (current, targets) in all.into_iter().zip(targets) {
        if sees_every_version(&actor, &tree, current.pipeline_id).await? {
            shown.push(Deployed {
                key: current.key,
                version: current.version.number,
                spec: current.version.spec.0,
                targets,
            });
        }
    }
    Ok(shown)
}

async fn sees_every_version(actor: &Actor, tree: &OrgTree, pipeline_id: u64) -> laravel::Result<bool> {
    let mut sources: Vec<String> = BiPipelineVersion::query()
        .filter(BiPipelineVersion::pipeline_id.eq(pipeline_id))
        .get()
        .await?
        .iter()
        .flat_map(|version| version.sources.0.iter().cloned())
        .collect();
    sources.sort_unstable();
    sources.dedup();
    visible(actor, tree, &sources).await
}
