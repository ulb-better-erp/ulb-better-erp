//! Bundle `metrics-reports` (#106, first slice #107; KPI-01, KPI-02): the
//! DORA metrics of every service, in plain words
//! (`okf/architecture/metrics-reports.md`).
//!
//! * **A service** is a System of the software catalog with an owning team
//!   (its catalog metadata). Its GitLab projects are the ones the system
//!   and its components name with Backstage's annotation
//!   `gitlab.com/project-slug`, and only among the projects of teams linked
//!   to GitLab: a catalog file cannot make the platform read another
//!   department's project.
//! * **Reading:** every hour ([`sync`]) the deployments, the merge requests
//!   they shipped and the incidents of those projects are read from GitLab
//!   and kept for [`ulb_bundle_metrics_reports::KEEP_DAYS`] days.
//! * **Who sees a service's metrics:** whoever holds [`VIEW`] on its owning
//!   team (the role "Leitung" of the department holds it, so the department
//!   head sees them by default, KPI-02) and is cleared for the data class
//!   of the service (DAC-02, `ulb_core::zone::data_access::may_view`). Everyone
//!   else gets `404`, and the list leaves the service out without a count.
//!   The release of reports to the levels above (KPI-04, KPI-05) comes with
//!   #108.

mod commands;
mod demo;
mod models;
mod page;
pub mod sync;

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;
use ulb_bundle_metrics_reports::dora::{self, Deployment, Dora, Incident};
use ulb_bundle_software_catalog::entity::{EntityRef, Kind};
use ulb_core::org::OrgTree;
use ulb_core::org::roles::Actor;
use ulb_core::zone::data_access::{self, Source};
use ulb_core::{Classified, InformationClass};

pub use models::{MetricsDeployment, MetricsIncident, MetricsProject};

use crate::org::OrgUnit;
use crate::registry::BundleEntry;
use crate::roles::PermissionEntry;

/// The bundle's key.
pub const KEY: &str = ulb_bundle_metrics_reports::KEY;

/// The key that shows the metrics of the services of a team.
pub const VIEW: &str = "metrics_reports.view";

/// Backstage's annotation that names an entity's GitLab project.
pub const PROJECT_SLUG: &str = "gitlab.com/project-slug";

/// The catalog field holding a service's data class (CAT-04).
pub const DATA_CLASS_FIELD: &str = "confidentiality_data";

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["gitlab-sync", "approvals", "software-catalog"],
        description: "Metrics per service: DORA from GitLab's deployments and incidents in plain words (KPI-01, KPI-02).",
    }
}

inventory::submit! {
    PermissionEntry {
        key: VIEW,
        root_only: false,
        description: "See the metrics of the services a team owns (the team and the units below it).",
    }
}

inventory::submit! {
    crate::registry::search::NotSearchable {
        bundle: KEY,
        reason: "one page per department with its services as tabs; services are found in the software catalog",
    }
}

/// Which projects are read: delivery data of linked teams (V2) [D].
impl Classified for MetricsProject {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Deployment times of a project, no person [D].
impl Classified for MetricsDeployment {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Open and close times of incidents, no title, no person [D].
impl Classified for MetricsIncident {
    const CLASS: InformationClass = InformationClass::V2;
}

/// One service: a catalog System with an owning team.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Service {
    /// Namespace of the System.
    pub namespace: String,
    /// Name of the System.
    pub name: String,
    /// Its title, else its name.
    pub title: String,
    /// The owning team.
    pub owner: u64,
    /// The data class of the service (default V2).
    pub class: InformationClass,
    /// The GitLab project paths of the system and its components.
    pub projects: BTreeSet<String>,
}

fn slug_of(document: &Value) -> Option<String> {
    document["metadata"]["annotations"][PROJECT_SLUG]
        .as_str()
        .map(str::trim)
        .filter(|slug| !slug.is_empty())
        .map(str::to_owned)
}

/// Every service of the catalog, by namespace and name. A System without
/// an owning team is none: nobody would see it.
///
/// # Errors
///
/// A database error.
pub async fn services() -> laravel::Result<Vec<Service>> {
    use crate::bundles::software_catalog::{entities, meta};
    let all = entities().await?;
    let values = meta::all_values().await?;
    let mut projects: BTreeMap<EntityRef, BTreeSet<String>> = BTreeMap::new();
    for entity in &all {
        let Some(slug) = slug_of(&entity.document) else {
            continue;
        };
        let system = if entity.kind == Some(Kind::System) {
            Some(entity.reference.clone())
        } else {
            entity
                .text("spec.system")
                .and_then(|text| EntityRef::parse(text, Some("system"), &entity.reference.namespace).ok())
        };
        if let Some(system) = system {
            projects.entry(system).or_default().insert(slug);
        }
    }
    let mut found = Vec::new();
    for entity in all.iter().filter(|entity| entity.kind == Some(Kind::System)) {
        let reference = &entity.reference;
        let Some(stored) = values.get(&reference.to_string()) else {
            continue;
        };
        let Some(owner) = ulb_bundle_software_catalog::meta::owner_of(stored) else {
            continue;
        };
        found.push(Service {
            namespace: reference.namespace.clone(),
            name: reference.name.clone(),
            title: entity.text("metadata.title").unwrap_or(&reference.name).to_owned(),
            owner,
            class: ulb_bundle_software_catalog::meta::class_of(stored, DATA_CLASS_FIELD),
            projects: projects.remove(reference).unwrap_or_default(),
        });
    }
    found.sort_by(|a, b| (&a.namespace, &a.name).cmp(&(&b.namespace, &b.name)));
    Ok(found)
}

/// Whether `actor` sees the metrics of `service`: [`VIEW`] on its owning
/// team and clearance for its data class. The one place this is decided.
#[must_use]
pub fn visible(actor: &Actor, tree: &OrgTree, service: &Service) -> bool {
    actor.holds(tree, VIEW, service.owner)
        && data_access::may_view(
            actor,
            tree,
            crate::zones::ZONE,
            &[Source {
                class: service.class,
                owner: service.owner,
            }],
        )
}

/// The services `viewer_id` sees.
///
/// # Errors
///
/// A database error.
pub async fn visible_services(viewer_id: u64) -> laravel::Result<Vec<Service>> {
    let actor = crate::roles::actor(viewer_id).await?;
    let tree = crate::org::load_tree().await?;
    Ok(services()
        .await?
        .into_iter()
        .filter(|service| visible(&actor, &tree, service))
        .collect())
}

/// A service in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceView {
    pub namespace: String,
    pub name: String,
    pub title: String,
    /// The owning team's name.
    pub team: Option<String>,
}

async fn view_of(service: &Service) -> laravel::Result<ServiceView> {
    Ok(ServiceView {
        namespace: service.namespace.clone(),
        name: service.name.clone(),
        title: service.title.clone(),
        team: OrgUnit::find(service.owner).await?.map(|unit| unit.name),
    })
}

/// The services `viewer_id` sees, for the list.
///
/// # Errors
///
/// A database error.
pub async fn listing(viewer_id: u64) -> laravel::Result<Vec<ServiceView>> {
    let mut views = Vec::new();
    for service in visible_services(viewer_id).await? {
        views.push(view_of(&service).await?);
    }
    Ok(views)
}

/// One project of a service as read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectView {
    /// Its GitLab path.
    pub path: String,
    /// When it was last read (seconds since the epoch), if ever.
    pub read_at: Option<i64>,
    /// Why the last read failed, if it did.
    pub problem: Option<String>,
}

/// The metrics of one service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Metrics {
    pub service: ServiceView,
    pub dora: Dora,
    /// The projects read, by path.
    pub projects: Vec<ProjectView>,
    /// Paths the catalog names that are no project of a linked team, so
    /// they are not read.
    pub unread: Vec<String>,
}

/// The metrics of service `namespace/name` for `viewer_id` at `now_ms`.
///
/// # Errors
///
/// `404` for a service that does not exist or that the viewer may not
/// see (alike); a database error.
pub async fn metrics(viewer_id: u64, namespace: &str, name: &str, now_ms: i64) -> laravel::Result<Metrics> {
    let service = visible_services(viewer_id)
        .await?
        .into_iter()
        .find(|service| service.namespace == namespace && service.name == name)
        .ok_or_else(|| laravel::abort(404))?;
    let paths: Vec<String> = service.projects.iter().cloned().collect();
    let read = if paths.is_empty() {
        Vec::new()
    } else {
        MetricsProject::query()
            .filter(MetricsProject::path.is_in(paths))
            .order_by(MetricsProject::path)
            .get()
            .await?
    };
    let ids: Vec<u64> = read.iter().map(|project| project.gitlab_project_id).collect();
    let (deployments, incidents) = if ids.is_empty() {
        (Vec::new(), Vec::new())
    } else {
        let deployments = MetricsDeployment::query()
            .filter(MetricsDeployment::gitlab_project_id.is_in(ids.clone()))
            .get()
            .await?
            .into_iter()
            .map(|row| Deployment {
                finished_at: row.finished_ms,
                merged_at: row.merged_ms.0,
            })
            .collect::<Vec<_>>();
        let incidents = MetricsIncident::query()
            .filter(MetricsIncident::gitlab_project_id.is_in(ids))
            .get()
            .await?
            .into_iter()
            .map(|row| Incident {
                opened_at: row.opened_ms,
                closed_at: row.closed_ms,
            })
            .collect::<Vec<_>>();
        (deployments, incidents)
    };
    let known: BTreeSet<&str> = read.iter().map(|project| project.path.as_str()).collect();
    let unread = service
        .projects
        .iter()
        .filter(|path| !known.contains(path.as_str()))
        .cloned()
        .collect();
    Ok(Metrics {
        service: view_of(&service).await?,
        dora: dora::compute(now_ms, &deployments, &incidents),
        projects: read
            .into_iter()
            .map(|project| ProjectView {
                path: project.path,
                read_at: project.read_at.map(|at| at.as_second()),
                problem: project.problem,
            })
            .collect(),
        unread,
    })
}

/// Now in milliseconds since the epoch.
#[must_use]
pub fn now_ms() -> i64 {
    laravel::now().timestamp().as_millisecond()
}
