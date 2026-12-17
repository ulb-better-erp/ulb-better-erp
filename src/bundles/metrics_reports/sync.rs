//! The deliveries of the services' projects read from GitLab (#107,
//! KPI-01): every hour, for every project a service names that belongs to
//! a team linked to GitLab, the production deployments since the last read
//! (the first read goes back [`KEEP_DAYS`] days), the merge requests each
//! one shipped, and the incidents changed since the last read.
//!
//! * A project GitLab does not answer for keeps what was read before and
//!   says why on the page; the next run tries again from the same point.
//! * Rows older than [`KEEP_DAYS`] days are deleted at every run.

use std::collections::BTreeSet;

use laravel::db;
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use serde::Serialize;
use ulb_bundle_metrics_reports::gitlab::{ProjectRead, read_project};
use ulb_bundle_metrics_reports::{DAY_MS, KEEP_DAYS, iso8601};

use super::{KEY, MetricsProject, now_ms, services};
use crate::bundles::gitlab_sync::commands::{fetch_structure, stored_links};
use crate::bundles::gitlab_sync::settings::connect;

/// What one run did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Projects read.
    pub projects: usize,
    /// Deployments stored (new or again).
    pub deployments: usize,
    /// Incidents stored.
    pub incidents: usize,
    /// Projects GitLab did not answer for, one sentence each.
    pub failed: Vec<String>,
}

fn id(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// Reads every project a service names among the projects of linked teams.
///
/// # Errors
///
/// `422` when GitLab is not configured, `502` when its structure cannot be
/// read; a database error.
pub async fn read() -> laravel::Result<Report> {
    let (_, http) = connect().map_err(|_| laravel::abort_with(422, "GitLab is not configured"))?;
    let wanted: BTreeSet<String> = services()
        .await?
        .into_iter()
        .flat_map(|service| service.projects)
        .collect();
    let structure = fetch_structure().await?.with_links(&stored_links().await?);
    let mut report = Report::default();
    let now = now_ms();
    for team in structure.teams.iter().filter(|team| team.unit_id.is_some()) {
        for project in team
            .projects
            .iter()
            .filter(|project| wanted.contains(&project.path_with_namespace))
        {
            report.projects += 1;
            let row = MetricsProject::first_where(MetricsProject::gitlab_project_id.eq(project.id)).await?;
            let start = first_start(now);
            let deployed_after = row.as_ref().and_then(|row| row.deployed_after_ms).unwrap_or(start);
            let changed_after = row.as_ref().and_then(|row| row.changed_after_ms).unwrap_or(start);
            match read_project(&http, project.id, &iso8601(deployed_after), &iso8601(changed_after)).await {
                Ok(read) => {
                    report.deployments += read.deployments.len();
                    report.incidents += read.incidents.len();
                    store_read(project.id, &project.path_with_namespace, &read, deployed_after, now).await?;
                }
                Err(failure) => {
                    let problem = failure.to_string();
                    report
                        .failed
                        .push(format!("{}: {problem}", project.path_with_namespace));
                    put_project(project.id, &project.path_with_namespace, None, Some(&problem)).await?;
                }
            }
        }
    }
    forget_before(now - KEEP_DAYS * DAY_MS).await?;
    Ok(report)
}

/// Where the first read of a project starts: [`KEEP_DAYS`] days back, at
/// midnight UTC, so every read of one day asks GitLab the same.
#[must_use]
pub fn first_start(now: i64) -> i64 {
    (now - KEEP_DAYS * DAY_MS).div_euclid(DAY_MS) * DAY_MS
}

/// Stores what one read of `project` (at `path`) brought and moves the
/// project's start: deployments
/// continue after the last one read; incidents after the time the read
/// began (a change during the read is read again, never missed).
pub async fn store_read(
    project: u64,
    path: &str,
    read: &ProjectRead,
    deployed_after: i64,
    began: i64,
) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let project_id = id(project);
    for item in &read.deployments {
        let (deployment_id, environment) = (id(item.id), item.environment.clone());
        let finished = item.deployment.finished_at;
        let merged = serde_json::to_string(&item.deployment.merged_at)
            .map_err(|error| laravel::abort_with(500, error.to_string()))?;
        db::query!(
            "INSERT INTO metrics_deployments (gitlab_project_id, deployment_id, environment, finished_ms, merged_ms,
                 created_at, updated_at)
             VALUES ({project_id}, {deployment_id}, {environment}, {finished}, CAST({merged} AS jsonb), {now}, {now})
             ON CONFLICT (deployment_id) DO UPDATE SET environment = EXCLUDED.environment,
                 finished_ms = EXCLUDED.finished_ms, merged_ms = EXCLUDED.merged_ms, updated_at = EXCLUDED.updated_at"
        )
        .statement()
        .await?;
    }
    for item in &read.incidents {
        let incident_id = id(item.id);
        let (opened, closed) = (item.incident.opened_at, item.incident.closed_at);
        db::query!(
            "INSERT INTO metrics_incidents (gitlab_project_id, incident_id, opened_ms, closed_ms, created_at, updated_at)
             VALUES ({project_id}, {incident_id}, {opened}, {closed}, {now}, {now})
             ON CONFLICT (incident_id) DO UPDATE SET opened_ms = EXCLUDED.opened_ms, closed_ms = EXCLUDED.closed_ms,
                 updated_at = EXCLUDED.updated_at"
        )
        .statement()
        .await?;
    }
    let last = read
        .deployments
        .iter()
        .map(|item| item.deployment.finished_at)
        .max()
        .unwrap_or(deployed_after);
    put_project(project, path, Some((last, began)), None).await
}

/// Stores the project's row: its new starts after a read, or its problem
/// after a failure (the starts stay).
async fn put_project(
    project: u64,
    path: &str,
    starts: Option<(i64, i64)>,
    problem: Option<&str>,
) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let (project_id, path) = (id(project), path.to_owned());
    let problem = problem.map(str::to_owned);
    let (deployed, changed) = starts.unzip();
    let read_at = starts.map(|_| now);
    db::query!(
        "INSERT INTO metrics_projects (gitlab_project_id, path, deployed_after_ms, changed_after_ms, read_at, problem,
             created_at, updated_at)
         VALUES ({project_id}, {path}, {deployed}, {changed}, {read_at}, {problem}, {now}, {now})
         ON CONFLICT (gitlab_project_id) DO UPDATE SET path = EXCLUDED.path,
             deployed_after_ms = COALESCE(EXCLUDED.deployed_after_ms, metrics_projects.deployed_after_ms),
             changed_after_ms = COALESCE(EXCLUDED.changed_after_ms, metrics_projects.changed_after_ms),
             read_at = COALESCE(EXCLUDED.read_at, metrics_projects.read_at),
             problem = EXCLUDED.problem, updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    Ok(())
}

/// Deletes deployments that finished and incidents that were opened before
/// `before`, unless still open.
async fn forget_before(before: i64) -> laravel::Result<()> {
    db::query!("DELETE FROM metrics_deployments WHERE finished_ms < {before}")
        .statement()
        .await?;
    db::query!(
        "DELETE FROM metrics_incidents WHERE opened_ms < {before} AND closed_ms IS NOT NULL AND closed_ms < {before}"
    )
    .statement()
    .await?;
    Ok(())
}

/// The hourly read.
#[derive(Debug, Queueable)]
pub struct ReadDeliveries;

inventory::submit! {
    crate::outbox::connections::ScheduledFlow { job: "metrics_reports.read", connection: crate::outbox::connections::GITLAB }
}

/// The hourly read when it may run, with its outcome: `None` while the
/// GitLab connection is not cleared for the data, GitLab is not configured
/// or the bundle is off.
///
/// # Errors
///
/// A database error while reading the switches; the job then fails. A
/// failed read is the inner result, which the job only logs.
pub async fn run() -> laravel::Result<Option<laravel::Result<Report>>> {
    if !crate::outbox::connections::admit("metrics_reports.read").await {
        return Ok(None);
    }
    let switches = crate::registry::all_switches().await?;
    if connect().is_err() || !ulb_core::registry::is_on(KEY, None, &switches, &crate::registry::depends_on) {
        return Ok(None);
    }
    Ok(Some(read().await))
}

#[job(name = "metrics_reports.read", timeout = 10.minutes())]
impl ReadDeliveries {
    async fn handle(self) -> laravel::Result<()> {
        match run().await? {
            Some(Ok(report)) => tracing::info!(
                projects = report.projects,
                deployments = report.deployments,
                failed = report.failed.len(),
                "metrics read"
            ),
            Some(Err(error)) => tracing::warn!(%error, "metrics read failed"),
            None => {}
        }
        Ok(())
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(ReadDeliveries).hourly_at(23).without_overlapping();
}
