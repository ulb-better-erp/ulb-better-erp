//! What GitLab tells about the delivery of one project (KPI-01), through
//! the requests and the transport of the bundle `gitlab-sync`:
//!
//! * its production environments: tier `production`, or named
//!   `production` when GitLab gives no tier;
//! * the successful deployments to them that finished after a time, the
//!   oldest first, and for each the merge requests it shipped;
//! * its incidents changed after a time (opened or closed).
//!
//! At most [`MAX_DEPLOYMENTS`] deployments are read per run (each costs a
//! request for its merge requests); the rest follows in the next run, which
//! starts after the last one read.

use serde::Deserialize;
use ulb_bundle_gitlab_sync::api::{Failure, Request, Transport, fetch_all};
use ulb_bundle_gitlab_sync::delivery::environments_of;
use ulb_bundle_gitlab_sync::items::millis;

use crate::dora::{Deployment, Incident};

/// Deployments read per project and run at most.
pub const MAX_DEPLOYMENTS: usize = 200;

/// The tier and the name of a production environment.
pub const PRODUCTION: &str = "production";

/// The successful deployments to environment `environment` of `project`
/// that finished after `after` (ISO 8601), the oldest first. GitLab needs
/// `status=success` and `order_by=finished_at` for that filter.
#[must_use]
pub fn deployments(project: u64, environment: &str, after: &str) -> Request {
    Request {
        query: vec![
            ("environment", environment.to_owned()),
            ("status", "success".to_owned()),
            ("order_by", "finished_at".to_owned()),
            ("sort", "asc".to_owned()),
            ("finished_after", after.to_owned()),
        ],
        ..Request::new(format!("/projects/{project}/deployments"))
    }
}

/// The merge requests deployment `deployment` of `project` shipped.
#[must_use]
pub fn shipped(project: u64, deployment: u64) -> Request {
    Request::new(format!("/projects/{project}/deployments/{deployment}/merge_requests"))
}

/// The incidents of `project` changed after `after` (ISO 8601).
#[must_use]
pub fn incidents(project: u64, after: &str) -> Request {
    Request {
        query: vec![
            ("issue_type", "incident".to_owned()),
            ("scope", "all".to_owned()),
            ("updated_after", after.to_owned()),
        ],
        ..Request::new(format!("/projects/{project}/issues"))
    }
}

#[derive(Debug, Deserialize)]
struct Deployable {
    #[serde(default)]
    finished_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitLabDeployment {
    id: u64,
    updated_at: String,
    #[serde(default)]
    deployable: Option<Deployable>,
}

impl GitLabDeployment {
    /// When the job finished; the deployment's last change when GitLab
    /// names no job.
    fn finished_at(&self) -> Option<i64> {
        self.deployable
            .as_ref()
            .and_then(|job| job.finished_at.as_deref())
            .and_then(millis)
            .or_else(|| millis(&self.updated_at))
    }
}

#[derive(Debug, Deserialize)]
struct Shipped {
    #[serde(default)]
    merged_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitLabIncident {
    id: u64,
    created_at: String,
    #[serde(default)]
    closed_at: Option<String>,
}

/// One deployment as read, with GitLab's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadDeployment {
    /// GitLab's id.
    pub id: u64,
    /// The environment it went to.
    pub environment: String,
    /// When it finished and the merge times of what it shipped.
    pub deployment: Deployment,
}

/// One incident as read, with GitLab's id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadIncident {
    /// GitLab's id.
    pub id: u64,
    /// When it was opened and closed.
    pub incident: Incident,
}

/// What one run read of a project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectRead {
    /// Deployments, the oldest first.
    pub deployments: Vec<ReadDeployment>,
    /// Incidents changed after the start.
    pub incidents: Vec<ReadIncident>,
    /// Whether deployments were left for the next run.
    pub more: bool,
}

/// Whether an environment is production.
#[must_use]
pub fn is_production(tier: Option<&str>, name: &str) -> bool {
    tier.map_or(name == PRODUCTION, |tier| tier == PRODUCTION)
}

/// Reads `project`: deployments that finished after `deployed_after` and
/// incidents changed after `changed_after` (both ISO 8601). A time stamp
/// that cannot be read leaves its record out.
///
/// # Errors
///
/// When GitLab cannot be asked or refuses one of the lists.
pub async fn read_project(
    transport: &impl Transport,
    project: u64,
    deployed_after: &str,
    changed_after: &str,
) -> Result<ProjectRead, Failure> {
    let mut read = ProjectRead::default();
    let mut found = Vec::new();
    for environment in environments_of(transport, project).await? {
        if !is_production(environment.tier.as_deref(), &environment.name) {
            continue;
        }
        let listed: Vec<GitLabDeployment> =
            fetch_all(transport, &deployments(project, &environment.name, deployed_after)).await?;
        found.extend(
            listed
                .into_iter()
                .filter_map(|deployment| Some((deployment.finished_at()?, deployment.id, environment.name.clone()))),
        );
    }
    found.sort_unstable();
    read.more = found.len() > MAX_DEPLOYMENTS;
    found.truncate(MAX_DEPLOYMENTS);
    for (finished_at, id, environment) in found {
        let merge_requests: Vec<Shipped> = fetch_all(transport, &shipped(project, id)).await?;
        let merged_at = merge_requests
            .iter()
            .filter_map(|request| request.merged_at.as_deref().and_then(millis))
            .collect();
        read.deployments.push(ReadDeployment {
            id,
            environment,
            deployment: Deployment { finished_at, merged_at },
        });
    }
    let listed: Vec<GitLabIncident> = fetch_all(transport, &incidents(project, changed_after)).await?;
    read.incidents = listed
        .into_iter()
        .filter_map(|incident| {
            Some(ReadIncident {
                id: incident.id,
                incident: Incident {
                    opened_at: millis(&incident.created_at)?,
                    closed_at: incident.closed_at.as_deref().and_then(millis),
                },
            })
        })
        .collect();
    Ok(read)
}

#[cfg(test)]
#[path = "gitlab_tests.rs"]
mod tests;
