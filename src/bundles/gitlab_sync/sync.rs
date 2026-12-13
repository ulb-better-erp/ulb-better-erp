//! The two directions of the work item sync (#19, GRD-08, GRD-09):
//!
//! * Platform -> GitLab: the outbox delivers `gitlab.issue.create` (the
//!   issue of a new work item, found again by its marker after a repeated
//!   delivery) and `gitlab.issue.update` (title or state). GitLab's answer
//!   becomes the read model; a change of title or state is an event of the
//!   account that asked for it.
//! * GitLab -> platform: every minute (and on `gitlab_sync.sync`) the pull
//!   reads the issues below the root group that changed since its cursor.
//!   An issue of a linked team that the platform does not know becomes a
//!   work item of that team's unit; a changed title or state is an event
//!   of source `gitlab` with GitLab's time stamp, stored once per change.
//!
//! Polling, not webhooks [D]: no inbound route, no shared secret, and the
//! tests stay deterministic; one request per minute per root group.

use laravel::db;
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use serde::{Deserialize, Serialize};
use serde_json::json;
use ulb_bundle_gitlab_sync::api::Failure;
use ulb_bundle_gitlab_sync::items::{self as rules, Change, Issue, Pulled, Snapshot};
use ulb_core::events::{self as events, Actor, NewEvent};
use ulb_core::outbox::Outcome;

use super::KEY;
use super::commands::{fetch_structure, require_manage, stored_links};
use super::items::{PREFIX, append, record, ref_id, snapshot};
use super::models::{GitLabPullCursor, WorkItem};
use super::settings::connect;
use super::transport::Http;
use crate::outbox::{Delivery, HandlerFuture, OutboxHandler};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf, to_json};

/// Outbox kind: create the GitLab issue of a new work item.
pub const CREATE_KIND: &str = "gitlab.issue.create";

/// Outbox kind: send a change of a work item to GitLab.
pub const UPDATE_KIND: &str = "gitlab.issue.update";

inventory::submit! { OutboxHandler {
    kind: CREATE_KIND,
    run: deliver_create,
    connection: crate::outbox::Connection::External { kind: "gitlab", carries: ulb_core::InformationClass::V2 },
} }
inventory::submit! { OutboxHandler {
    kind: UPDATE_KIND,
    run: deliver_update,
    connection: crate::outbox::Connection::External { kind: "gitlab", carries: ulb_core::InformationClass::V2 },
} }

/// The outcome of a failed GitLab call: a retry where one can help.
fn failed(failure: &Failure) -> Outcome {
    if rules::worth_retrying(failure) {
        Outcome::Retry(failure.to_string())
    } else {
        Outcome::Reject(failure.to_string())
    }
}

/// The transport, or a retry: GitLab may be configured later.
fn gitlab() -> Result<Http, Outcome> {
    connect().map(|(_, http)| http).map_err(|health| {
        Outcome::Retry(
            health
                .problems
                .first()
                .cloned()
                .unwrap_or_else(|| "GitLab is not configured".to_owned()),
        )
    })
}

/// A database error as an outcome: try again.
fn database(error: &laravel::Error) -> Outcome {
    Outcome::Retry(format!("database: {error}"))
}

#[derive(Debug, Deserialize)]
struct CreatePayload {
    item: u64,
}

fn deliver_create(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        let Ok(payload) = serde_json::from_value::<CreatePayload>(delivery.payload) else {
            return Outcome::Reject("payload is no work item".to_owned());
        };
        create_issue(payload.item)
            .await
            .unwrap_or_else(|error| database(&error))
    })
}

async fn create_issue(number: u64) -> laravel::Result<Outcome> {
    let Some(item) = WorkItem::find(number).await? else {
        return Ok(Outcome::Reject(format!("{PREFIX}-{number} is gone")));
    };
    if item.gitlab_issue_id.is_some() {
        return Ok(Outcome::Delivered);
    }
    let http = match gitlab() {
        Ok(http) => http,
        Err(outcome) => return Ok(outcome),
    };
    match rules::ensure_created(&http, item.gitlab_project_id, item.id, &item.title).await {
        Ok(issue) => {
            take_issue(item, &issue).await?;
            Ok(Outcome::Delivered)
        }
        Err(failure) => {
            let outcome = failed(&failure);
            if matches!(outcome, Outcome::Reject(_)) {
                mark_failed(item).await?;
            }
            Ok(outcome)
        }
    }
}

/// Stores GitLab's ids and state of the issue of `item`.
async fn take_issue(item: WorkItem, issue: &Issue) -> laravel::Result<WorkItem> {
    let mut item = item;
    laravel::model::update!(item {
        gitlab_issue_id: Some(issue.id),
        gitlab_iid: Some(issue.iid),
        title: issue.title.clone(),
        state: issue.state.as_str(),
        web_url: Some(issue.web_url.clone()),
        gitlab_updated_at: Some(issue.updated_at.clone()),
        sync_state: "synced"
    })
    .await?;
    Ok(item)
}

async fn mark_failed(item: WorkItem) -> laravel::Result<()> {
    let mut item = item;
    laravel::model::update!(item { sync_state: "failed" }).await?;
    Ok(())
}

#[derive(Debug, Deserialize)]
struct UpdatePayload {
    item: u64,
    user: u64,
    change: Change,
}

fn deliver_update(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        let Ok(payload) = serde_json::from_value::<UpdatePayload>(delivery.payload) else {
            return Outcome::Reject("payload is no change of a work item".to_owned());
        };
        update_issue(payload).await.unwrap_or_else(|error| database(&error))
    })
}

async fn update_issue(payload: UpdatePayload) -> laravel::Result<Outcome> {
    let Some(item) = WorkItem::find(payload.item).await? else {
        return Ok(Outcome::Reject(format!("{PREFIX}-{} is gone", payload.item)));
    };
    let Some(iid) = item.gitlab_iid else {
        return Ok(Outcome::Reject(format!("{PREFIX}-{} has no GitLab issue", item.id)));
    };
    let http = match gitlab() {
        Ok(http) => http,
        Err(outcome) => return Ok(outcome),
    };
    match rules::apply(&http, item.gitlab_project_id, iid, &payload.change).await {
        Ok(issue) => {
            let before = snapshot(&item);
            let after = issue.snapshot();
            let user = payload.user;
            db::transaction(async |_| {
                let item = take_issue(item, &issue).await?;
                if before != after {
                    record(item.id, Actor::Account(user), "updated", Some(&before), &after).await?;
                }
                Ok::<_, laravel::Error>(())
            })
            .await?;
            Ok(Outcome::Delivered)
        }
        Err(failure) => {
            let outcome = failed(&failure);
            if matches!(outcome, Outcome::Reject(_)) {
                mark_failed(item).await?;
            }
            Ok(outcome)
        }
    }
}

/// What one pull did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct PullReport {
    /// Issues read.
    pub read: u32,
    /// New work items from GitLab.
    pub created: u32,
    /// Work items whose title or state changed in GitLab.
    pub changed: u32,
    /// Issues in projects of no linked team.
    pub skipped: u32,
}

/// Pulls the issues changed in GitLab since the last pull.
///
/// # Errors
///
/// `422` when GitLab is not (correctly) configured, `502` when it does not
/// answer as expected; database errors. The cursor moves only after every
/// issue is stored, so a failed pull is repeated whole.
pub async fn pull() -> laravel::Result<PullReport> {
    let structure = fetch_structure().await?.with_links(&stored_links().await?);
    let (_, http) = connect().map_err(|_| laravel::abort_with(422, "GitLab is not configured"))?;
    let group = structure.department.group.id;
    let stored = GitLabPullCursor::query()
        .filter(GitLabPullCursor::group_id.eq(group))
        .first()
        .await?;
    let after = stored.as_ref().map(|cursor| cursor.updated_after.clone());
    let issues = rules::changed(&http, group, after.as_deref())
        .await
        .map_err(|failure| laravel::abort_with(502, failure.to_string()))?;
    let mut report = PullReport::default();
    for issue in &issues {
        report.read += 1;
        let owner = rules::owner(&structure, issue.project_id);
        match take_pulled(issue, owner).await? {
            Taken::Created => report.created += 1,
            Taken::Changed => report.changed += 1,
            Taken::Skipped => report.skipped += 1,
            Taken::Same => {}
        }
    }
    if let Some(next) = rules::cursor(&issues, after.as_deref())
        && after.as_deref() != Some(next)
    {
        match stored {
            Some(mut cursor) => {
                laravel::model::update!(cursor {
                    updated_after: next.to_owned()
                })
                .await?;
            }
            None => {
                laravel::model::create!(GitLabPullCursor {
                    group_id: group,
                    updated_after: next.to_owned()
                })
                .await?;
            }
        }
    }
    Ok(report)
}

enum Taken {
    Created,
    Changed,
    Same,
    Skipped,
}

/// The work item an issue belongs to: by its GitLab id, else by the
/// platform's marker in a pending item of the same project (the pull came
/// before the outbox stored GitLab's answer).
async fn known(issue: &Issue) -> laravel::Result<Option<WorkItem>> {
    if let Some(item) = WorkItem::query()
        .filter(WorkItem::gitlab_issue_id.eq(issue.id))
        .first()
        .await?
    {
        return Ok(Some(item));
    }
    let Some(number) = issue.marked_item() else {
        return Ok(None);
    };
    Ok(WorkItem::find(number)
        .await?
        .filter(|item| item.gitlab_issue_id.is_none() && item.gitlab_project_id == issue.project_id))
}

/// GitLab's time of a change, never later than now: a clock far ahead
/// must not block the pull (the log refuses events from the future).
fn occurred(stamp: &str) -> i64 {
    let now = laravel::now().timestamp().as_millisecond();
    rules::millis(stamp).map_or(now, |at| at.min(now))
}

/// The author of an issue as an external actor, when the log takes the name.
fn author(issue: &Issue) -> Actor {
    issue
        .author
        .as_ref()
        .filter(|person| events::check_link(events::GITLAB, &person.name).is_ok())
        .map_or(Actor::System, |person| Actor::External(person.name.clone()))
}

async fn take_pulled(issue: &Issue, owner: Option<u64>) -> laravel::Result<Taken> {
    let item = known(issue).await?;
    let stored = item.as_ref().map(snapshot);
    match (rules::compare(stored.as_ref(), issue), item) {
        (Pulled::New, _) => match owner {
            Some(unit) => {
                create_pulled(issue, unit).await?;
                Ok(Taken::Created)
            }
            None => Ok(Taken::Skipped),
        },
        (Pulled::Changed { before, after }, Some(item)) => {
            change_pulled(issue, item, &before, &after).await?;
            Ok(Taken::Changed)
        }
        (_, Some(item)) => {
            if item.gitlab_issue_id.is_none() || item.gitlab_updated_at.as_deref() != Some(issue.updated_at.as_str()) {
                take_issue(item, issue).await?;
            }
            Ok(Taken::Same)
        }
        (Pulled::Changed { .. } | Pulled::Same, None) => Ok(Taken::Same),
    }
}

async fn create_pulled(issue: &Issue, unit: u64) -> laravel::Result<()> {
    db::transaction(async |_| {
        let item = laravel::model::create!(WorkItem {
            org_unit_id: unit,
            gitlab_project_id: issue.project_id,
            gitlab_issue_id: Some(issue.id),
            gitlab_iid: Some(issue.iid),
            title: issue.title.clone(),
            state: issue.state.as_str(),
            web_url: Some(issue.web_url.clone()),
            gitlab_updated_at: Some(issue.updated_at.clone()),
            sync_state: "synced"
        })
        .await?;
        append(NewEvent {
            artifact: ref_id(item.id)?,
            actor: author(issue),
            action: "created".to_owned(),
            source: events::GITLAB.to_owned(),
            occurred_at_ms: Some(occurred(&issue.created_at)),
            external_id: Some(format!("issue/{}/created", issue.id)),
            before: None,
            after: Some(issue.snapshot().to_value()),
            scope: None,
        })
        .await
    })
    .await
}

async fn change_pulled(issue: &Issue, item: WorkItem, before: &Snapshot, after: &Snapshot) -> laravel::Result<()> {
    db::transaction(async |_| {
        let item = take_issue(item, issue).await?;
        // GitLab's issue list does not tell who changed it; the GitLab
        // link shows it. The platform names no one it cannot know.
        append(NewEvent {
            artifact: ref_id(item.id)?,
            actor: Actor::System,
            action: "updated".to_owned(),
            source: events::GITLAB.to_owned(),
            occurred_at_ms: Some(occurred(&issue.updated_at)),
            external_id: Some(rules::change_id(issue)),
            before: Some(before.to_value()),
            after: Some(after.to_value()),
            scope: None,
        })
        .await
    })
    .await
}

/// The scheduled pull: only while GitLab is configured and the bundle is
/// on for the instance.
#[derive(Debug, Queueable)]
pub struct PullGitLabIssues;

inventory::submit! { crate::outbox::connections::ScheduledFlow { job: "gitlab_sync.pull", connection: crate::outbox::connections::GITLAB } }

#[job(name = "gitlab_sync.pull", timeout = 4.minutes())]
impl PullGitLabIssues {
    async fn handle(self) -> laravel::Result<()> {
        if !crate::outbox::connections::admit("gitlab_sync.pull").await {
            return Ok(());
        }
        let switches = crate::registry::all_switches().await?;
        if connect().is_err() || !ulb_core::registry::is_on(KEY, None, &switches, &crate::registry::depends_on) {
            return Ok(());
        }
        match pull().await {
            Ok(report) => {
                tracing::info!(
                    read = report.read,
                    created = report.created,
                    changed = report.changed,
                    "gitlab pull"
                );
                Ok(())
            }
            Err(error) => {
                tracing::warn!(%error, "gitlab pull failed");
                Ok(())
            }
        }
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(PullGitLabIssues).every_minute();
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.sync", method: Method::Post, path: "/api/gitlab/sync", status: 200,
        description: "Pulls the issues changed in GitLab since the last pull now (it also runs every minute): new \
                      issues of linked teams become work items, changed titles and states are recorded in their \
                      history. Needs gitlab_sync.manage at the root.",
        input_schema: || json!({ "type": "object" }),
        run: sync_now,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.sync", space: SpaceOf::Instance } }

fn sync_now(call: Call) -> CommandFuture {
    Box::pin(async move {
        require_manage(&call.user).await?;
        to_json(pull().await?)
    })
}
