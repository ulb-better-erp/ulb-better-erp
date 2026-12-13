//! The catalog read from GitLab (#337, CAT-02): every 15 minutes (and on
//! `software_catalog.sync`) the `catalog-info.yaml` of every project of a
//! linked team is read (`ulb_bundle_software_catalog::gitlab`), polling
//! like the work item pull of `gitlab-sync` [V].
//!
//! * Only projects of linked teams: no free repository URL, so the catalog
//!   cannot be made to call another host.
//! * A new blob replaces the project's entities; an unchanged one costs
//!   one request and is not read again.
//! * A file that is gone, no longer reads, or whose project left the
//!   linked teams leaves its entities as orphans (Backstage's rule): they
//!   stay, and the page says why. The file back clears it.
//! * A reference that another source holds already stays with that source
//!   (the first stays); both sides show the conflict.

use std::collections::BTreeSet;

use laravel::db;
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use serde::Serialize;
use serde_json::json;
use ulb_bundle_gitlab_sync::structure::Project;
use ulb_bundle_software_catalog::gitlab::{self, Outcome};

use super::models::CatalogSource;
use super::{KEY, store_source};
use crate::bundles::gitlab_sync::commands::{fetch_structure, require_manage, stored_links};
use crate::bundles::gitlab_sync::settings::connect;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf, to_json};

/// State of a source whose entities are current.
pub const READ: &str = "read";
/// State of a source whose file is gone.
pub const MISSING: &str = "missing";
/// State of a source whose file no longer reads.
pub const BROKEN: &str = "broken";
/// State of a source whose project is no longer in a linked team.
pub const GONE: &str = "gone";

/// Why a source is `missing`.
pub const FILE_GONE: &str = "catalog-info.yaml is no longer at the top of the default branch";

/// Why a source is `gone`.
pub const PROJECT_GONE: &str = "the project is no longer in a team linked to GitLab";

/// What one run did, project by project.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Report {
    /// Projects of linked teams.
    pub projects: usize,
    /// Files read anew.
    pub read: usize,
    /// Files whose blob the catalog had read already.
    pub unchanged: usize,
    /// Projects without a file.
    pub missing: usize,
    /// Files that do not read.
    pub broken: usize,
    /// Sources whose project left the linked teams.
    pub gone: usize,
    /// Merge requests of catalog changes whose state changed (#339).
    pub merge_requests: usize,
    /// Projects GitLab did not answer for, one sentence each: their
    /// entities stay as they are.
    pub failed: Vec<String>,
}

/// One source as it is to be stored.
#[derive(Debug, Clone)]
pub struct SourceRow<'a> {
    pub source: &'a str,
    pub project: Option<u64>,
    pub unit: Option<u64>,
    pub path: &'a str,
    pub web_url: Option<&'a str>,
    pub state: &'a str,
    pub blob: Option<&'a str>,
    pub problem: Option<&'a str>,
    pub refused: &'a [String],
    pub conflicts: &'a [String],
}

fn json_text<T: Serialize>(value: &T) -> laravel::Result<String> {
    serde_json::to_string(value).map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// Stores `row` (one statement, so two runs at once keep one row).
///
/// # Errors
///
/// A database error.
pub async fn put_source(row: &SourceRow<'_>) -> laravel::Result<()> {
    let (refused, conflicts) = (json_text(&row.refused)?, json_text(&row.conflicts)?);
    let now = laravel::now().timestamp();
    let (source, path, state) = (row.source.to_owned(), row.path.to_owned(), row.state.to_owned());
    let web_url = row.web_url.map(str::to_owned);
    let blob = row.blob.map(str::to_owned);
    let problem = row.problem.map(str::to_owned);
    let project = row.project.map(|id| i64::try_from(id).unwrap_or(i64::MAX));
    let unit = row.unit.map(|id| i64::try_from(id).unwrap_or(i64::MAX));
    db::query!(
        "INSERT INTO catalog_sources (source, gitlab_project_id, org_unit_id, path, web_url, state, blob_id, problem,
             refused, conflicts, checked_at, created_at, updated_at)
         VALUES ({source}, {project}, {unit}, {path}, {web_url}, {state}, {blob}, {problem},
             CAST({refused} AS jsonb), CAST({conflicts} AS jsonb), {now}, {now}, {now})
         ON CONFLICT (source) DO UPDATE SET gitlab_project_id = EXCLUDED.gitlab_project_id,
             org_unit_id = EXCLUDED.org_unit_id, path = EXCLUDED.path, web_url = EXCLUDED.web_url,
             state = EXCLUDED.state, blob_id = EXCLUDED.blob_id, problem = EXCLUDED.problem,
             refused = EXCLUDED.refused, conflicts = EXCLUDED.conflicts, checked_at = EXCLUDED.checked_at,
             updated_at = EXCLUDED.updated_at"
    )
    .statement()
    .await?;
    Ok(())
}

/// The blob not to read again: a file read (or broken) without a
/// conflict. A file with a conflict is read each time, so it takes its
/// references once their holder lets go of them.
fn known(row: Option<&CatalogSource>) -> Option<&str> {
    row.filter(|row| (row.state == READ || row.state == BROKEN) && row.conflicts.0.is_empty())
        .and_then(|row| row.blob_id.as_deref())
}

/// Reads every project of a linked team.
///
/// # Errors
///
/// `422` when GitLab is not configured, `502` when its structure cannot be
/// read; a database error.
pub async fn sync() -> laravel::Result<Report> {
    let (_, http) = connect().map_err(|_| laravel::abort_with(422, "GitLab is not configured"))?;
    let structure = fetch_structure().await?.with_links(&stored_links().await?);
    let mut report = Report::default();
    let mut seen = BTreeSet::new();
    for team in &structure.teams {
        let Some(unit) = team.unit_id else { continue };
        for project in &team.projects {
            report.projects += 1;
            seen.insert(gitlab::source_of(project.id));
            let source = gitlab::source_of(project.id);
            let row = CatalogSource::first_where(CatalogSource::source.eq(source.as_str())).await?;
            match gitlab::read_project(&http, project.id, known(row.as_ref())).await {
                Ok(outcome) => take(row.as_ref(), unit, project, outcome, &mut report).await?,
                Err(failure) => report
                    .failed
                    .push(format!("{}: {failure}", project.path_with_namespace)),
            }
        }
    }
    report.gone = mark_gone(&seen).await?;
    report.merge_requests = super::change::refresh(&http).await?;
    Ok(report)
}

/// What became of one project's file.
async fn take(
    row: Option<&CatalogSource>,
    unit: u64,
    project: &Project,
    outcome: Outcome,
    report: &mut Report,
) -> laravel::Result<()> {
    let source = gitlab::source_of(project.id);
    let mut stored = SourceRow {
        source: &source,
        project: Some(project.id),
        unit: Some(unit),
        path: &project.path_with_namespace,
        web_url: Some(&project.web_url),
        state: READ,
        blob: None,
        problem: None,
        refused: &[],
        conflicts: &[],
    };
    let (refused, conflicts);
    match outcome {
        Outcome::Unchanged => {
            report.unchanged += 1;
            let Some(row) = row else { return Ok(()) };
            stored.state = &row.state;
            stored.blob = row.blob_id.as_deref();
            stored.problem = row.problem.as_deref();
            stored.refused = &row.refused.0;
            stored.conflicts = &row.conflicts.0;
            return put_source(&stored).await;
        }
        Outcome::Read { blob, read } => {
            report.read += 1;
            let mut entities = read.entities;
            for entity in &mut entities {
                gitlab::annotate(entity, &project.web_url);
            }
            let result = store_source(&source, &entities).await?;
            refused = read
                .problems
                .iter()
                .map(|(document, problem)| format!("document {document}: {problem}"))
                .collect::<Vec<_>>();
            conflicts = result.conflicts;
            stored.refused = &refused;
            stored.conflicts = &conflicts;
            return put_source(&SourceRow {
                blob: Some(&blob),
                ..stored
            })
            .await;
        }
        Outcome::Missing => {
            report.missing += 1;
            if row.is_none() {
                return Ok(());
            }
            stored.state = MISSING;
            put_source(&SourceRow {
                problem: Some(FILE_GONE),
                ..stored
            })
            .await
        }
        Outcome::Broken { blob, problem } => {
            report.broken += 1;
            stored.state = BROKEN;
            put_source(&SourceRow {
                blob: Some(&blob),
                problem: Some(&problem),
                ..stored
            })
            .await
        }
    }
}

/// Marks the GitLab sources whose project was not among the linked
/// teams' projects; their entities stay as orphans.
async fn mark_gone(seen: &BTreeSet<String>) -> laravel::Result<usize> {
    let rows = CatalogSource::query()
        .filter(CatalogSource::gitlab_project_id.is_not_null())
        .get()
        .await?;
    let mut gone = 0;
    for row in rows
        .iter()
        .filter(|row| !seen.contains(&row.source) && row.state != GONE)
    {
        gone += 1;
        put_source(&SourceRow {
            source: &row.source,
            project: row.gitlab_project_id,
            unit: row.org_unit_id,
            path: &row.path,
            web_url: row.web_url.as_deref(),
            state: GONE,
            blob: None,
            problem: Some(PROJECT_GONE),
            refused: &row.refused.0,
            conflicts: &[],
        })
        .await?;
    }
    Ok(gone)
}

/// The scheduled read: only while GitLab is configured and the bundle is
/// on for the instance.
#[derive(Debug, Queueable)]
pub struct SyncCatalog;

inventory::submit! { crate::outbox::connections::ScheduledFlow { job: "software_catalog.sync", connection: crate::outbox::connections::GITLAB } }

#[job(name = "software_catalog.sync", timeout = 10.minutes())]
impl SyncCatalog {
    async fn handle(self) -> laravel::Result<()> {
        if !crate::outbox::connections::admit("software_catalog.sync").await {
            return Ok(());
        }
        let switches = crate::registry::all_switches().await?;
        if connect().is_err() || !ulb_core::registry::is_on(KEY, None, &switches, &crate::registry::depends_on) {
            return Ok(());
        }
        match sync().await {
            Ok(report) => tracing::info!(
                projects = report.projects,
                read = report.read,
                failed = report.failed.len(),
                "catalog sync"
            ),
            Err(error) => tracing::warn!(%error, "catalog sync failed"),
        }
        Ok(())
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(SyncCatalog).every_fifteen_minutes().without_overlapping();
}

inventory::submit! {
    Command {
        bundle: KEY, name: "software_catalog.sync", method: Method::Post, path: "/api/catalog/sync", status: 200,
        description: "Reads the catalog-info.yaml of every project of a team linked to GitLab now (it also runs \
                      every 15 minutes): new files replace their project's entities, a file that is gone or broken \
                      leaves them as orphans. Needs gitlab_sync.manage at the root.",
        input_schema: || json!({ "type": "object" }),
        run: sync_now,
    }
}
inventory::submit! { CommandSpace { command: "software_catalog.sync", space: SpaceOf::Instance } }

fn sync_now(call: Call) -> CommandFuture {
    Box::pin(async move {
        require_manage(&call.user).await?;
        to_json(sync().await?)
    })
}
