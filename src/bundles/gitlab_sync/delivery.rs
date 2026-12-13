//! Merge requests, pipelines and environments of a work item (#20, ANF-02,
//! WI-10): the view `gitlab_sync.items.delivery`, GitLab's webhook and the
//! polling fallback that keep its copy fresh. The rules are
//! `ulb_bundle_gitlab_sync::delivery`.
//!
//! * Webhook `POST /webhooks/gitlab` (`app::http::webhooks`): the token
//!   of `GITLAB_WEBHOOK_TOKEN_FILE` in `X-Gitlab-Token`, else `404`. A
//!   merge request, pipeline or deployment event queues
//!   [`RefreshFromGitLab`], so GitLab gets its answer at once and the view
//!   follows within seconds.
//! * Fallback: every minute [`RefreshOldest`] reads the work items and
//!   projects read longest ago, [`ITEMS_PER_RUN`] and
//!   [`PROJECTS_PER_RUN`] at a time, so a lost webhook is caught up and
//!   GitLab is not flooded.

use crate::outbox::connections::GITLAB;
use std::collections::BTreeMap;

use laravel::db;
use laravel::http::StatusCode;
use laravel::model::create;
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use serde::Serialize;
use serde_json::json;
use ulb_bundle_gitlab_sync::delivery::{self as rules, EVENT_HEADER, Hook, TOKEN_HEADER};

use super::KEY;
use super::items::visible_item;
use super::models::{GitLabEnvironment, GitLabMergeRequest, GitLabRefresh, WorkItem};
use super::settings::{connect, webhook_token};
use super::transport::Http;
use crate::http::webhooks::{Inbound, Webhook, WebhookFuture};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};

/// Work items the fallback reads per run.
pub const ITEMS_PER_RUN: usize = 10;

/// Projects whose environments the fallback reads per run.
pub const PROJECTS_PER_RUN: usize = 2;

fn item_subject(number: u64) -> String {
    format!("item:{number}")
}

fn project_subject(project: u64) -> String {
    format!("project:{project}")
}

/// Notes that `subject` was tried just now, and read when `read`. Every
/// try moves the subject to the end of the fallback's line, so subjects
/// GitLab keeps refusing cannot take every run's places.
pub(crate) async fn touch(subject: &str, read: bool) -> laravel::Result<()> {
    let now = laravel::now().timestamp();
    let stored = GitLabRefresh::query()
        .filter(GitLabRefresh::subject.eq(subject))
        .first()
        .await?;
    match stored {
        Some(mut row) => {
            let refreshed_at = if read { Some(now) } else { row.refreshed_at };
            laravel::model::update!(row {
                attempted_at: now,
                refreshed_at: refreshed_at
            })
            .await?;
        }
        None => {
            create!(GitLabRefresh {
                subject: subject,
                attempted_at: now,
                refreshed_at: read.then_some(now)
            })
            .await?;
        }
    }
    Ok(())
}

/// Reads the merge requests of `item` from GitLab and replaces its copy.
/// An item without issue has none. A failed call keeps the old copy and
/// counts as tried, not read.
///
/// # Errors
///
/// Database errors.
pub async fn refresh_item(http: &Http, item: &WorkItem) -> laravel::Result<()> {
    let Some(iid) = item.gitlab_iid else {
        return Ok(());
    };
    let linked = match rules::merge_requests_of(http, item.gitlab_project_id, iid).await {
        Ok(linked) => linked,
        Err(failure) => {
            tracing::warn!(item = item.id, %failure, "merge requests not read");
            return touch(&item_subject(item.id), false).await;
        }
    };
    let number = item.id;
    db::transaction(async |_| {
        GitLabMergeRequest::query()
            .filter(GitLabMergeRequest::work_item_id.eq(number))
            .delete()
            .await?;
        for link in &linked {
            let request = &link.merge_request;
            let pipeline = link.pipeline.as_ref();
            create!(GitLabMergeRequest {
                work_item_id: number,
                project_id: request.project_id,
                merge_request_id: request.id,
                iid: request.iid,
                title: request.title.chars().take(255).collect::<String>(),
                state: request.state.chars().take(16).collect::<String>(),
                source_branch: request.source_branch.chars().take(255).collect::<String>(),
                web_url: request.web_url.clone(),
                pipeline_id: pipeline.map(|pipeline| pipeline.id),
                pipeline_status: pipeline.map(|pipeline| pipeline.status.chars().take(32).collect::<String>()),
                pipeline_web_url: pipeline.map(|pipeline| pipeline.web_url.clone())
            })
            .await?;
        }
        touch(&item_subject(number), true).await
    })
    .await
}

/// Reads the environments of `project` from GitLab and replaces its copy.
/// A failed call keeps the old copy and counts as tried, not read.
///
/// # Errors
///
/// Database errors.
pub async fn refresh_environments(http: &Http, project: u64) -> laravel::Result<()> {
    let found = match rules::environments_of(http, project).await {
        Ok(found) => found,
        Err(failure) => {
            tracing::warn!(project, %failure, "environments not read");
            return touch(&project_subject(project), false).await;
        }
    };
    db::transaction(async |_| {
        GitLabEnvironment::query()
            .filter(GitLabEnvironment::project_id.eq(project))
            .delete()
            .await?;
        for environment in &found {
            create!(GitLabEnvironment {
                project_id: project,
                environment_id: environment.id,
                name: environment.name.chars().take(255).collect::<String>(),
                state: environment.state.chars().take(16).collect::<String>(),
                tier: environment
                    .tier
                    .as_ref()
                    .map(|tier| tier.chars().take(32).collect::<String>()),
                external_url: environment.external_url.clone()
            })
            .await?;
        }
        touch(&project_subject(project), true).await
    })
    .await
}

/// Whether the scheduled and queued refreshes may call GitLab: configured
/// and the bundle on for the instance.
async fn may_refresh() -> laravel::Result<Option<Http>> {
    let switches = crate::registry::all_switches().await?;
    if !ulb_core::registry::is_on(KEY, None, &switches, &crate::registry::depends_on) {
        return Ok(None);
    }
    Ok(connect().ok().map(|(_, http)| http))
}

/// The refresh a webhook asked for.
#[derive(Debug, Queueable)]
pub struct RefreshFromGitLab {
    /// The project of the event.
    pub project: u64,
    /// The merge request of the event, if any.
    pub merge_request: Option<u64>,
    /// Issue numbers of the project that the merge request's text names.
    pub mentions: Vec<u64>,
    /// Whether the project's environments may have changed.
    pub environments: bool,
}

impl RefreshFromGitLab {
    /// What `hook` asks for; `None` for an ignored event.
    #[must_use]
    pub fn of(hook: Hook) -> Option<Self> {
        match hook {
            Hook::MergeRequest { project, iid, mentions } => Some(Self {
                project,
                merge_request: Some(iid),
                mentions,
                environments: false,
            }),
            Hook::Pipeline { project, merge_request } => Some(Self {
                project,
                merge_request,
                mentions: Vec::new(),
                environments: true,
            }),
            Hook::Deployment { project } => Some(Self {
                project,
                merge_request: None,
                mentions: Vec::new(),
                environments: true,
            }),
            Hook::Ignored => None,
        }
    }

    /// The work items to read again: the ones the merge request is linked
    /// to already, and the issues of the project its text names.
    async fn items(&self) -> laravel::Result<Vec<WorkItem>> {
        let mut numbers: Vec<u64> = match self.merge_request {
            Some(iid) => {
                GitLabMergeRequest::query()
                    .filter(GitLabMergeRequest::project_id.eq(self.project) & GitLabMergeRequest::iid.eq(iid))
                    .pluck(GitLabMergeRequest::work_item_id)
                    .await?
            }
            None => Vec::new(),
        };
        if !self.mentions.is_empty() {
            let named: Vec<u64> = WorkItem::query()
                .filter(WorkItem::gitlab_project_id.eq(self.project) & WorkItem::gitlab_iid.is_in(&self.mentions))
                .pluck(WorkItem::id)
                .await?;
            numbers.extend(named);
        }
        numbers.sort_unstable();
        numbers.dedup();
        WorkItem::query().filter(WorkItem::id.is_in(&numbers)).get().await
    }
}

inventory::submit! { crate::outbox::connections::ScheduledFlow { job: "gitlab_sync.refresh", connection: GITLAB } }

#[job(name = "gitlab_sync.refresh", timeout = 4.minutes())]
impl RefreshFromGitLab {
    async fn handle(self) -> laravel::Result<()> {
        if !crate::outbox::connections::admit("gitlab_sync.refresh").await {
            return Ok(());
        }
        let Some(http) = may_refresh().await? else {
            return Ok(());
        };
        for item in self.items().await? {
            refresh_item(&http, &item).await?;
        }
        if self.environments {
            refresh_environments(&http, self.project).await?;
        }
        Ok(())
    }
}

/// The scheduled fallback: the work items and projects read longest ago.
#[derive(Debug, Queueable)]
pub struct RefreshOldest;

/// The `count` subjects of `candidates` tried longest ago (never tried
/// first), oldest first.
async fn oldest(candidates: Vec<(u64, String)>, count: usize) -> laravel::Result<Vec<u64>> {
    let subjects: Vec<String> = candidates.iter().map(|(_, subject)| subject.clone()).collect();
    let read: BTreeMap<String, i64> = GitLabRefresh::query()
        .filter(GitLabRefresh::subject.is_in(&subjects))
        .get()
        .await?
        .into_iter()
        .map(|row| (row.subject, row.attempted_at.as_millisecond()))
        .collect();
    let mut ordered: Vec<(Option<i64>, u64)> = candidates
        .into_iter()
        .map(|(key, subject)| (read.get(&subject).copied(), key))
        .collect();
    ordered.sort_unstable();
    Ok(ordered.into_iter().take(count).map(|(_, key)| key).collect())
}

/// One fallback run: [`ITEMS_PER_RUN`] work items and
/// [`PROJECTS_PER_RUN`] projects, those tried longest ago first.
///
/// # Errors
///
/// Database errors.
pub async fn refresh_oldest(http: &Http) -> laravel::Result<()> {
    let items = WorkItem::query()
        .filter(WorkItem::gitlab_iid.is_not_null())
        .order_by(WorkItem::id)
        .get()
        .await?;
    let candidates = items.iter().map(|item| (item.id, item_subject(item.id))).collect();
    let chosen = oldest(candidates, ITEMS_PER_RUN).await?;
    for item in items.iter().filter(|item| chosen.contains(&item.id)) {
        refresh_item(http, item).await?;
    }
    let mut projects: Vec<u64> = items.iter().map(|item| item.gitlab_project_id).collect();
    projects.sort_unstable();
    projects.dedup();
    let candidates = projects
        .iter()
        .map(|project| (*project, project_subject(*project)))
        .collect();
    for project in oldest(candidates, PROJECTS_PER_RUN).await? {
        refresh_environments(http, project).await?;
    }
    Ok(())
}

inventory::submit! { crate::outbox::connections::ScheduledFlow { job: "gitlab_sync.refresh_oldest", connection: GITLAB } }

#[job(name = "gitlab_sync.refresh_oldest", timeout = 4.minutes())]
impl RefreshOldest {
    async fn handle(self) -> laravel::Result<()> {
        if !crate::outbox::connections::admit("gitlab_sync.refresh_oldest").await {
            return Ok(());
        }
        match may_refresh().await? {
            Some(http) => refresh_oldest(&http).await,
            None => Ok(()),
        }
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(RefreshOldest).every_minute();
}

inventory::submit! {
    Webhook { bundle: KEY, path: "/webhooks/gitlab", handle: gitlab_webhook, connection: GITLAB }
}

fn gitlab_webhook(inbound: Inbound) -> WebhookFuture {
    Box::pin(async move {
        // Without a configured token, or with another, the endpoint does
        // not exist for the caller.
        let Some(expected) = webhook_token() else {
            return Ok(StatusCode::NOT_FOUND);
        };
        if !rules::token_matches(&expected, inbound.header(TOKEN_HEADER).unwrap_or_default()) {
            tracing::warn!("GitLab webhook with a wrong token");
            return Ok(StatusCode::NOT_FOUND);
        }
        let hook = rules::read_hook(inbound.header(EVENT_HEADER).unwrap_or_default(), &inbound.body);
        if let Some(refresh) = RefreshFromGitLab::of(hook) {
            refresh.dispatch().await?;
        }
        Ok(StatusCode::NO_CONTENT)
    })
}

/// A pipeline as the view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PipelineView {
    /// Such as `running`, `success`, `failed`.
    pub status: String,
    /// Link to it in GitLab.
    pub web_url: Option<String>,
}

/// An environment as the view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EnvironmentView {
    /// Such as `production` or `review/feature-x`.
    pub name: String,
    /// `available`, `stopping` or `stopped`.
    pub state: String,
    /// Such as `production`.
    pub tier: Option<String>,
    /// Where it runs.
    pub external_url: Option<String>,
    /// The merge request (number in the work item's project) this is the
    /// review app of.
    pub review_app_of: Option<u64>,
}

/// A merge request as the view shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MergeRequestView {
    /// Its project.
    pub project_id: u64,
    /// Its number in the project.
    pub iid: u64,
    /// Title.
    pub title: String,
    /// `opened`, `closed`, `locked` or `merged`.
    pub state: String,
    /// Branch it merges from.
    pub source_branch: String,
    /// Link to it in GitLab, with diffs and discussion (ANF-09).
    pub web_url: String,
    /// The latest pipeline.
    pub pipeline: Option<PipelineView>,
    /// Name of its review app among the environments, if one runs.
    pub review_app: Option<String>,
}

/// What a work item has reached in GitLab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeliveryView {
    /// `WI-<n>`.
    pub id: String,
    /// The merge requests, by project and number.
    pub merge_requests: Vec<MergeRequestView>,
    /// Every environment of the work item's project, by name.
    pub environments: Vec<EnvironmentView>,
    /// When the merge requests were last read from GitLab; `null` before
    /// the first read.
    pub refreshed_at: Option<String>,
}

/// The view of `item` from the stored copies.
///
/// # Errors
///
/// Database errors.
pub async fn delivery_of(item: &WorkItem) -> laravel::Result<DeliveryView> {
    let requests = GitLabMergeRequest::query()
        .filter(GitLabMergeRequest::work_item_id.eq(item.id))
        .get()
        .await?;
    let mut environments = GitLabEnvironment::query()
        .filter(GitLabEnvironment::project_id.eq(item.gitlab_project_id))
        .get()
        .await?;
    environments.sort_by(|a, b| a.name.cmp(&b.name));
    let review_app = |request: &GitLabMergeRequest| -> Option<String> {
        let name = rules::review_app_name(&request.source_branch);
        (request.project_id == item.gitlab_project_id
            && environments.iter().any(|environment| environment.name == name))
        .then_some(name)
    };
    let mut merge_requests: Vec<MergeRequestView> = requests
        .iter()
        .map(|request| MergeRequestView {
            project_id: request.project_id,
            iid: request.iid,
            title: request.title.clone(),
            state: request.state.clone(),
            source_branch: request.source_branch.clone(),
            web_url: request.web_url.clone(),
            pipeline: request.pipeline_status.clone().map(|status| PipelineView {
                status,
                web_url: request.pipeline_web_url.clone(),
            }),
            review_app: review_app(request),
        })
        .collect();
    merge_requests.sort_by_key(|request| (request.project_id, request.iid));
    let environments = environments
        .into_iter()
        .map(|environment| EnvironmentView {
            review_app_of: merge_requests
                .iter()
                .find(|request| request.review_app.as_deref() == Some(environment.name.as_str()))
                .map(|request| request.iid),
            name: environment.name,
            state: environment.state,
            tier: environment.tier,
            external_url: environment.external_url,
        })
        .collect();
    let refreshed_at = GitLabRefresh::query()
        .filter(GitLabRefresh::subject.eq(item_subject(item.id)))
        .first()
        .await?
        .and_then(|row| row.refreshed_at)
        .map(|at| at.to_string());
    Ok(DeliveryView {
        id: format!("{}-{}", super::items::PREFIX, item.id),
        merge_requests,
        environments,
        refreshed_at,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.items.delivery", method: Method::Get,
        path: "/api/work-items/{item_id}/delivery", status: 200,
        description: "How far a work item has come in GitLab: its merge requests with state and latest pipeline, \
                      and every environment of its project, review apps with the merge request they belong to. \
                      Kept fresh by GitLab's webhooks within seconds, and read again at least every few minutes.",
        input_schema: || json!({
            "type": "object",
            "properties": { "item_id": { "type": "integer", "minimum": 1 } },
            "required": ["item_id"],
        }),
        run: delivery_show,
    }
}
inventory::submit! {
    CommandSpace { command: "gitlab_sync.items.delivery", space: SpaceOf::Object(super::items::item_space) }
}
inventory::submit! {
    ShowsNoPersons {
        command: "gitlab_sync.items.delivery",
        reason: "merge requests, pipelines and environments of a work item: titles, states, links, no persons (#20)",
    }
}

fn delivery_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        to_json(delivery_of(&item).await?)
    })
}
