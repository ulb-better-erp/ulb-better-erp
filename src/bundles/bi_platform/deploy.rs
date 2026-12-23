//! Deploying pipeline versions (#376, PIPE-05, PIPE-10.2,
//! `okf/architecture/bi-pipelines.md`).
//!
//! * **Deploy:** a version reaches Airflow only when a second person deploys
//!   it (four eyes, P5): [`DEPLOY`] on the root, the pipeline visible to the
//!   deployer (the clearance for every source of every version, and for
//!   every service upstream through inputs of other pipelines, P2), and not
//!   the version's own author. The deployed pipelines together must still
//!   form one graph: a node written by two pipelines (P8), an input no
//!   deployed pipeline writes, a service outside the catalog or class V4 is
//!   refused with `422`, naming only nodes of the deployed pipeline (P9).
//!   Python nodes wait for the isolated runner (#423).
//! * **Deployed:** what the DAG factory reads: per deployed pipeline its
//!   version, spec and the table of every node, gold in the schema of its
//!   computed class. Only pipelines the caller may see are listed, so the
//!   technical account of Airflow gets what its clearance covers; one
//!   pipeline that no longer fits (a service left the catalog) is left out
//!   with everything downstream, the others keep running.
//! * Deployments are never changed or deleted: the latest one of a pipeline
//!   is its deployed version.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};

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

use super::pipelines::sources::{self, Floors};
use super::pipelines::{AUTHOR, VIEW, stored_spec};
use super::{BiPipeline, BiPipelineVersion, visible};
use crate::bundles::software_catalog::data_class;
use crate::org::load_tree;

/// The key that lets an account deploy versions of pipelines (on the root).
pub const DEPLOY: &str = "bi_platform.pipelines.deploy";

/// The connection kind of the warehouse (#369, B6): a technical account,
/// such as Airflow's, gets a deployed pipeline only when the pipeline's
/// class is cleared for this kind. It starts at V1 like every new kind;
/// clearing it for V2 needs four eyes (`data_access.connections.clear`).
pub const WAREHOUSE_KIND: &str = "bi-warehouse";

inventory::submit! {
    crate::outbox::connections::KindSource { bundle: super::KEY, kinds: || Box::pin(async { Ok(vec![WAREHOUSE_KIND.to_owned()]) }), target: |_| Box::pin(async { Ok(None) }) }
}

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

/// The deployed specs that pass today's rules ([`stored_spec`]), and
/// whether every deployed one did. A stored version that fails them is
/// left out with a warning, so it is never run and the graph of the others
/// stays (#866); downstream of it [`healthy`] drops what no longer fits.
fn valid_specs(currents: &[Current]) -> (Vec<Spec>, bool) {
    let mut specs = Vec::with_capacity(currents.len());
    for current in currents {
        match stored_spec(&current.version) {
            Ok(spec) => specs.push(spec),
            Err(error) => {
                tracing::warn!(key = %current.key, %error, "a deployed version fails today's rules, left out")
            }
        }
    }
    let all = specs.len() == currents.len();
    (specs, all)
}

/// The node names of every deployed version, read leniently from the
/// stored JSON: also a version that fails today's rules keeps its tables
/// (P8).
fn node_names(currents: &[Current], except: &str) -> BTreeSet<String> {
    currents
        .iter()
        .filter(|current| current.key != except)
        .filter_map(|current| current.version.spec.0.get("nodes").and_then(Value::as_array))
        .flatten()
        .filter_map(|node| node.get("name").and_then(Value::as_str))
        .map(str::to_owned)
        .collect()
}

/// The data class of every catalog service the specs read; a service
/// missing from the catalog counts as V2 of the root (#370). A class this
/// zone does not admit counts as V4, which no pipeline processes (B5,
/// #376): a source that rose above the zone after the deploy is dropped
/// from the graph with everything reading it, so the list stays complete
/// and the next sweep removes its tables from every layer.
async fn classes_of(specs: &[Spec], tree: &OrgTree) -> laravel::Result<BTreeMap<String, InformationClass>> {
    let mut classes = BTreeMap::new();
    for spec in specs {
        for service in ulb_bundle_bi_platform::pipeline_sources(spec) {
            if let Entry::Vacant(entry) = classes.entry(service) {
                let source = data_class::source(entry.key(), tree).await?;
                let class = access::dataset_class(&[source])
                    .ok()
                    .filter(|class| crate::zones::ZONE.admits(*class))
                    .unwrap_or(InformationClass::V4);
                entry.insert(class);
            }
        }
    }
    Ok(classes)
}

/// The node a problem of `pipeline::classes_with` is about: its first name in
/// backticks.
fn node_of(problem: &str) -> Option<&str> {
    problem.split('`').nth(1)
}

/// The deployed `specs` that still form one graph, with the lineage of
/// every node: a pipeline whose node is refused (a service left the
/// catalog or rose to V4), and everything downstream of it, is left out,
/// so one broken pipeline never stops the others.
fn healthy(
    mut specs: Vec<Spec>,
    classes: &BTreeMap<String, InformationClass>,
    floors: &Floors,
) -> (Vec<Spec>, BTreeMap<String, pipeline::Lineage>) {
    loop {
        match pipeline::classes_with(
            &specs,
            |service| classes.get(&service.to_lowercase()).copied(),
            |node| floors.of_node(node),
        ) {
            Ok(lineages) => return (specs, lineages),
            Err(problems) => {
                let refused: BTreeSet<&str> = problems.iter().filter_map(|problem| node_of(&problem.reason)).collect();
                let before = specs.len();
                specs.retain(|spec| !spec.nodes.iter().any(|node| refused.contains(node.name.as_str())));
                if specs.len() == before {
                    specs.clear();
                }
            }
        }
    }
}

/// Where every node of `spec` writes, gold in the schema of its class.
fn targets(spec: &Spec, lineages: &BTreeMap<String, pipeline::Lineage>) -> Vec<Target> {
    spec.nodes
        .iter()
        .map(|node| Target {
            node: node.name.clone(),
            schema: match node.kind.layer() {
                Layer::Bronze => "bronze".to_owned(),
                Layer::Silver => "silver".to_owned(),
                Layer::Gold => lineages
                    .get(&node.name)
                    .map_or_else(|| "gold_v4".to_owned(), |lineage| pipeline::schema(lineage.class)),
            },
            table: node.table().to_owned(),
        })
        .collect()
}

/// The catalog services upstream of every node of `spec`.
fn upstream(spec: &Spec, lineages: &BTreeMap<String, pipeline::Lineage>) -> Vec<String> {
    let services: BTreeSet<String> = spec
        .nodes
        .iter()
        .filter_map(|node| lineages.get(&node.name))
        .flat_map(|lineage| lineage.services.iter().cloned())
        .collect();
    services.into_iter().collect()
}

/// Deploys version `number` of `key` by a second person. `404` when the
/// pipeline or the version is missing or hidden; `422` without a number
/// (the version the reviewer saw, #866); `403` without [`DEPLOY`] or for
/// anyone who authored a version since the last deployed one ([`authors`]);
/// `422` when the stored version fails today's rules or the pipeline does
/// not fit the deployed graph. An input from a pipeline
/// the deployer may not see answers exactly like a missing one, and a
/// refusal names only nodes of this pipeline (P2, P9).
///
/// # Errors
///
/// `403`, `404`, `422`; a database error.
pub async fn deploy(user_id: u64, key: &str, number: Option<i64>) -> laravel::Result<DeploymentView> {
    let (actor, tree) = actor_and_tree(user_id).await?;
    if !holds(&actor, &tree, &[DEPLOY]) {
        return Err(laravel::abort_with(
            403,
            format!("deploying a pipeline needs {DEPLOY} on the root"),
        ));
    }
    let (pipeline, versions) = deployable(&actor, &tree, key).await?;
    let Some(number) = number else {
        return Err(laravel::abort_with(422, "name the version you reviewed"));
    };
    let version = versions
        .iter()
        .find(|version| version.number == number)
        .cloned()
        .ok_or_else(|| laravel::abort(404))?;
    if authors(&versions, &deployed_versions(pipeline.id).await?, number).contains(&user_id) {
        return Err(laravel::abort_with(
            403,
            "a version is deployed by a second person, not by anyone who wrote a version since the last \
             deployed one (four eyes)",
        ));
    }
    let spec = stored_spec(&version)?;
    if spec.nodes.iter().any(|node| matches!(node.kind, Kind::Python { .. })) {
        return Err(laravel::abort_with(
            422,
            "Python nodes run only in the isolated runner, which is not there yet (#423)",
        ));
    }
    locked(async || {
        let currents = current().await?;
        let (deployed, _) = valid_specs(&currents);
        let mut classes = classes_of(&deployed, &tree).await?;
        classes.extend(classes_of(std::slice::from_ref(&spec), &tree).await?);
        let mut every = deployed.clone();
        every.push(spec.clone());
        let floors = Floors::of(&every).await?;
        fits(&actor, &tree, &spec, &currents, deployed, &classes, &floors).await?;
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

/// `422` with the problems about nodes of `spec` only; the others name
/// nodes of pipelines the deployer may not see.
fn refused(spec: &Spec, problems: impl Iterator<Item = String>) -> laravel::Error {
    let own: BTreeSet<&str> = spec.nodes.iter().map(|node| node.name.as_str()).collect();
    let mut kept: Vec<String> = problems
        .filter(|problem| node_of(problem).is_some_and(|node| own.contains(node)))
        .collect();
    if kept.is_empty() {
        kept.push("the pipeline does not fit the deployed pipelines".to_owned());
    }
    laravel::abort_with(422, kept.join("\n"))
}

/// Whether `spec` fits in place of its pipeline's deployed version among
/// the `deployed` ones. First against the pipelines the deployer may see,
/// with the problems about the new pipeline's own nodes: a hidden pipeline
/// is not in that graph, so an input it writes answers exactly like one
/// nobody writes (P2, P9). Then against every deployed pipeline that still
/// fits today, with one message that names nothing: a node another
/// pipeline writes, also one left out for a broken source (P8), or a node
/// that a hidden pipeline reads.
async fn fits(
    actor: &Actor,
    tree: &OrgTree,
    spec: &Spec,
    currents: &[Current],
    deployed: Vec<Spec>,
    classes: &BTreeMap<String, InformationClass>,
    floors: &Floors,
) -> laravel::Result<()> {
    let class_of = |service: &str| classes.get(&service.to_lowercase()).copied();
    let floor_of = |node: &pipeline::Node| floors.of_node(node);
    let taken = node_names(currents, &spec.key);
    let (mut all, lineages) = healthy(deployed, classes, floors);
    let shown = seen_keys(actor, tree, currents, &all, &lineages, floors).await?;
    all.retain(|other| other.key != spec.key);
    let mut seen: Vec<Spec> = all.iter().filter(|other| shown.contains(&other.key)).cloned().collect();
    seen.push(spec.clone());
    pipeline::classes_with(&seen, class_of, floor_of)
        .map_err(|problems| refused(spec, problems.iter().map(|problem| problem.reason.clone())))?;
    all.push(spec.clone());
    if spec.nodes.iter().any(|node| taken.contains(&node.name))
        || pipeline::classes_with(&all, class_of, floor_of).is_err()
    {
        return Err(refused(spec, std::iter::empty()));
    }
    Ok(())
}

/// The ids of the versions of pipeline `pipeline_id` that were ever deployed.
async fn deployed_versions(pipeline_id: u64) -> laravel::Result<BTreeSet<u64>> {
    Ok(BiPipelineDeployment::query()
        .filter(BiPipelineDeployment::pipeline_id.eq(pipeline_id))
        .get()
        .await?
        .into_iter()
        .map(|deployment| deployment.version_id)
        .collect())
}

/// Who wrote a version of `versions` after the last one ever deployed up
/// to `number`, up to and including `number` (#866): none of them may deploy
/// `number`. Four eyes count the content, not the row: a colleague who saves
/// the author's file again with a new title does not make it reviewed.
///
/// A restore, a Git revert or a re-import saves older content under the
/// name of who saved it again (#1047): a version in that range whose
/// content was never deployed also counts every earlier author of the same
/// content. Content is the file as today's writer gives it, title and
/// docstrings aside.
fn authors(versions: &[BiPipelineVersion], deployed: &BTreeSet<u64>, number: i64) -> BTreeSet<u64> {
    let rows: Vec<Saved> = versions
        .iter()
        .map(|version| Saved {
            id: version.id,
            number: version.number,
            by: version.created_by,
        })
        .collect();
    authors_in(&rows, deployed, number, |at| content_of(&versions[at]))
}

/// What four eyes read of a version beside its content.
#[derive(Debug, Clone, Copy)]
struct Saved {
    id: u64,
    number: i64,
    by: u64,
}

/// [`authors`] over `rows`, with `content` the content of the row at an
/// index, computed only where it decides something: the rows in the range
/// and the deployed ones, the others only when a row in the range holds
/// content that was never deployed.
fn authors_in(
    rows: &[Saved],
    deployed: &BTreeSet<u64>,
    number: i64,
    content: impl Fn(usize) -> String,
) -> BTreeSet<u64> {
    let base = rows
        .iter()
        .filter(|row| row.number <= number && deployed.contains(&row.id))
        .map(|row| row.number)
        .max()
        .unwrap_or(0);
    let reviewed: BTreeSet<String> = (0..rows.len())
        .filter(|&at| deployed.contains(&rows[at].id))
        .map(&content)
        .collect();
    let mut refused = BTreeSet::new();
    let mut earlier: Option<Vec<(i64, u64, String)>> = None;
    for at in (0..rows.len()).filter(|&at| rows[at].number > base && rows[at].number <= number) {
        refused.insert(rows[at].by);
        let own = content(at);
        if reviewed.contains(&own) {
            continue;
        }
        let earlier = earlier.get_or_insert_with(|| {
            (0..rows.len())
                .filter(|&other| rows[other].number <= number)
                .map(|other| (rows[other].number, rows[other].by, content(other)))
                .collect()
        });
        refused.extend(
            earlier
                .iter()
                .filter(|(saved_at, _, text)| *saved_at < rows[at].number && *text == own)
                .map(|(_, by, _)| *by),
        );
    }
    refused
}

/// The content of `version` for four eyes: the file today's writer gives
/// for its spec with the title and docstrings left out; its stored text
/// when it no longer passes today's rules.
fn content_of(version: &BiPipelineVersion) -> String {
    match stored_spec(version) {
        Ok(mut spec) => {
            spec.title.clear();
            spec.doc.clear();
            for node in &mut spec.nodes {
                node.doc.clear();
            }
            pipeline::write(&spec)
        }
        Err(_) => version.text.clone(),
    }
}

/// The pipeline and its versions (by number), if the actor may see them.
async fn deployable(actor: &Actor, tree: &OrgTree, key: &str) -> laravel::Result<(BiPipeline, Vec<BiPipelineVersion>)> {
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
    Ok((pipeline, versions))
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
pub(crate) async fn record(pipeline_id: u64, version: &BiPipelineVersion, user_id: u64) -> laravel::Result<i64> {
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
/// every node: what the DAG factory runs. Needs [`VIEW`], [`AUTHOR`] or
/// [`DEPLOY`] on the root; a pipeline is listed only when the caller may
/// see every source of every version, every service upstream of its
/// nodes and every pipeline it reads from. A pipeline that no longer fits
/// the graph (a service left the catalog) is left out, the others stay.
///
/// The list comes with whether it is complete: the caller holds a key and
/// sees every pipeline that is listed for anyone. Only a complete list may
/// decide which tables leave the warehouse (B10): a lost role or clearance
/// must not wipe the layers (#376 review). A deployed version that fails
/// today's rules is left out and makes the list incomplete (#866). For a
/// technical account a pipeline above the clearance of [`WAREHOUSE_KIND`]
/// is left out too, and counts as seen: the sweep drops its tables (B6).
///
/// # Errors
///
/// A database error.
pub async fn deployed(user_id: u64) -> laravel::Result<(Vec<Deployed>, bool)> {
    let (actor, tree) = actor_and_tree(user_id).await?;
    if !holds(&actor, &tree, &[VIEW, AUTHOR, DEPLOY]) {
        return Ok((Vec::new(), false));
    }
    let all = current().await?;
    let (specs, every_valid) = valid_specs(&all);
    let classes = classes_of(&specs, &tree).await?;
    let floors = Floors::of(&specs).await?;
    let (specs, lineages) = healthy(specs, &classes, &floors);
    let seen = seen_keys(&actor, &tree, &all, &specs, &lineages, &floors).await?;
    let ceiling = warehouse_ceiling(user_id).await?;
    let mut shown = Vec::new();
    let mut above = 0;
    for current in all {
        let Some(spec) = specs.iter().find(|spec| spec.key == current.key) else {
            continue;
        };
        if ceiling.is_some_and(|ceiling| !access::may_transfer(crate::zones::ZONE, class_of(spec, &lineages), ceiling))
        {
            // Above the warehouse's clearance: not loaded, and its tables
            // leave every layer on the next sweep (B6).
            above += 1;
            continue;
        }
        if seen.contains(&current.key) {
            shown.push(Deployed {
                key: current.key,
                version: current.version.number,
                targets: targets(spec, &lineages),
                // The checked spec, not the stored JSON: a key the
                // validator never read does not reach Airflow (#866).
                spec: serde_json::to_value(spec).map_err(|error| laravel::abort_with(500, error.to_string()))?,
            });
        }
    }
    // A version that fails today's rules keeps its tables until it is
    // replaced: the list is not complete, so no sweep drops them (#866).
    let complete = every_valid && shown.len() + above == specs.len();
    Ok((shown, complete))
}

/// The class a technical account may load into the warehouse: the
/// clearance of [`WAREHOUSE_KIND`]; `None` for a person, whose own
/// clearance already limits what they see.
async fn warehouse_ceiling(user_id: u64) -> laravel::Result<Option<InformationClass>> {
    use crate::identity::account::AccountKind;
    // Only a person known as one goes without the ceiling: a missing user
    // or an unknown kind is held to it (closed side).
    let person = crate::models::User::find(user_id)
        .await?
        .and_then(|user| AccountKind::parse(&user.kind))
        .is_some_and(|kind| kind != AccountKind::Technical);
    if person {
        return Ok(None);
    }
    Ok(Some(crate::outbox::connections::cleared(WAREHOUSE_KIND).await?))
}

/// The highest class of any node of `spec`; V4 for a node without lineage.
fn class_of(spec: &Spec, lineages: &BTreeMap<String, pipeline::Lineage>) -> InformationClass {
    spec.nodes
        .iter()
        .map(|node| {
            lineages
                .get(&node.name)
                .map_or(InformationClass::V4, |lineage| lineage.class)
        })
        .max()
        .unwrap_or(InformationClass::V4)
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
    // A source of an older version that rose above the zone is seen by no
    // one: it would hide the pipeline from every caller for good, so the
    // list stays incomplete and the sweep never drops that source's rows
    // elsewhere (#1046). The deployed version never reads it (`healthy`
    // drops a pipeline that does); every other source still counts.
    let mut admitted = Vec::with_capacity(sources.len());
    for reference in &sources {
        let source = data_class::source(reference, tree).await?;
        if crate::zones::ZONE.admits(source.class) {
            admitted.push(source);
        }
    }
    Ok(access::may_view(actor, tree, crate::zones::ZONE, &admitted))
}

/// The keys of the deployed `specs` the actor may see: every source of
/// every version of the pipeline, every service upstream of its nodes,
/// and every pipeline it reads from seen too (an older version of an
/// upstream pipeline can name a service a newer one dropped).
async fn seen_keys(
    actor: &Actor,
    tree: &OrgTree,
    currents: &[Current],
    specs: &[Spec],
    lineages: &BTreeMap<String, pipeline::Lineage>,
    floors: &Floors,
) -> laravel::Result<BTreeSet<String>> {
    let mut seen = BTreeSet::new();
    for spec in specs {
        let Some(current) = currents.iter().find(|current| current.key == spec.key) else {
            continue;
        };
        if sees_every_version(actor, tree, current.pipeline_id).await?
            && visible(actor, tree, &upstream(spec, lineages)).await?
            && sources::cleared(actor, tree, spec, floors).await?
        {
            seen.insert(spec.key.clone());
        }
    }
    let writer: BTreeMap<&str, &str> = specs
        .iter()
        .flat_map(|spec| {
            spec.nodes
                .iter()
                .map(move |node| (node.name.as_str(), spec.key.as_str()))
        })
        .collect();
    loop {
        let hidden: Vec<String> = specs
            .iter()
            .filter(|spec| seen.contains(&spec.key))
            .filter(|spec| {
                spec.nodes.iter().flat_map(|node| &node.inputs).any(|input| {
                    writer
                        .get(input.as_str())
                        .is_some_and(|key| *key != spec.key && !seen.contains(*key))
                })
            })
            .map(|spec| spec.key.clone())
            .collect();
        if hidden.is_empty() {
            return Ok(seen);
        }
        for key in hidden {
            seen.remove(&key);
        }
    }
}

#[cfg(test)]
#[path = "four_eyes_tests.rs"]
mod four_eyes_tests;
