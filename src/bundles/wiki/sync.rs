//! The two directions of the wiki sync (#35, CHT-08, GRD-04):
//!
//! * Platform -> GitLab: the outbox delivers `gitlab.wiki.create` (a new
//!   page, found again after a repeated delivery) and `gitlab.wiki.update`
//!   (title and text). Every delivery sends the page's text as it is now,
//!   so an older entry never brings back an older text; GitLab's answer
//!   becomes the copy only while no newer change waits.
//! * GitLab -> platform: every minute (and on `wiki.sync`) the pull reads
//!   the group wiki of every linked team space. A page made in GitLab
//!   becomes a page of the space, a page changed there replaces the copy,
//!   a page deleted there leaves the copy. A copy with a change of the
//!   platform waiting is left alone: the outbox sends it, the later write
//!   wins, in GitLab.
//!
//! Polling, as for the work items [D]: GitLab sends no webhook for group
//! wikis that would name the changed text, and the tests stay
//! deterministic; one request per linked space per minute.

use laravel::db;
use laravel::queue::{Queueable, job};
use laravel::schedule::{self, Schedule};
use serde::{Deserialize, Serialize};
use serde_json::json;
use ulb_bundle_gitlab_sync::api::Failure;
use ulb_bundle_wiki::{self as rules, Created, Page, Pulled, Text};
use ulb_core::outbox::Outcome;

use super::{FAILED, KEY, PENDING, WikiPage, require_edit, team_link};
use crate::bundles::gitlab_sync::settings::connect;
use crate::bundles::gitlab_sync::transport::Http;
use crate::outbox::{Delivery, HandlerFuture, OutboxHandler};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf, to_json};
use crate::spaces::{Space, require_visible};

/// Outbox kind: create a new page in the team's GitLab wiki.
pub const CREATE_KIND: &str = "gitlab.wiki.create";

/// Outbox kind: send the title and text of a page to GitLab.
pub const UPDATE_KIND: &str = "gitlab.wiki.update";

inventory::submit! { OutboxHandler {
    kind: CREATE_KIND,
    run: deliver_entry,
    connection: crate::outbox::Connection::External { kind: "gitlab", carries: ulb_core::InformationClass::V2 },
} }
inventory::submit! { OutboxHandler {
    kind: UPDATE_KIND,
    run: deliver_entry,
    connection: crate::outbox::Connection::External { kind: "gitlab", carries: ulb_core::InformationClass::V2 },
} }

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

#[derive(Debug, Deserialize)]
struct Payload {
    page: u64,
}

fn deliver_entry(delivery: Delivery) -> HandlerFuture {
    Box::pin(async move {
        let Ok(payload) = serde_json::from_value::<Payload>(delivery.payload) else {
            return Outcome::Reject("payload is no wiki page".to_owned());
        };
        deliver(payload.page)
            .await
            .unwrap_or_else(|error| Outcome::Retry(format!("database: {error}")))
    })
}

/// Sends page `id` as it is now: creates it in GitLab when it has no slug,
/// else changes it there.
async fn deliver(id: u64) -> laravel::Result<Outcome> {
    let Some(page) = WikiPage::find(id).await? else {
        return Ok(Outcome::Reject(format!("wiki page {id} is gone")));
    };
    if page.sync_state != PENDING {
        // A later delivery of the same text took GitLab's answer already.
        return Ok(Outcome::Delivered);
    }
    let http = match gitlab() {
        Ok(http) => http,
        Err(outcome) => return Ok(outcome),
    };
    let text = Text {
        title: page.title.clone(),
        content: page.content.clone(),
    };
    let answer = match page.slug.as_deref() {
        None => match rules::ensure_created(&http, page.group_id, &text).await {
            Ok(Created::Page(answer)) => Ok(answer),
            Ok(Created::Taken(_)) => {
                mark_failed(&page).await?;
                return Ok(Outcome::Reject(
                    "GitLab's wiki has a page of this title with another text".to_owned(),
                ));
            }
            Err(failure) => Err(failure),
        },
        Some(slug) => rules::apply(&http, page.group_id, slug, &text, &page.format).await,
    };
    match answer {
        Ok(answer) => {
            take(&page, &answer).await?;
            Ok(Outcome::Delivered)
        }
        Err(failure) => failed(&page, &failure).await,
    }
}

/// The outcome of a failed GitLab call: a retry where one can help, else
/// the page shows `failed`.
async fn failed(page: &WikiPage, failure: &Failure) -> laravel::Result<Outcome> {
    if rules::worth_retrying(failure) {
        return Ok(Outcome::Retry(failure.to_string()));
    }
    mark_failed(page).await?;
    Ok(Outcome::Reject(failure.to_string()))
}

/// `failed`, unless a newer change came in meanwhile (its own entry tries).
async fn mark_failed(page: &WikiPage) -> laravel::Result<()> {
    let (id, version, now) = (
        page.id.cast_signed(),
        page.version.cast_signed(),
        laravel::now().timestamp(),
    );
    db::query!(
        "UPDATE wiki_pages SET sync_state = {FAILED}, updated_at = {now}
         WHERE id = {id} AND version = {version} AND sync_state = {PENDING}"
    )
    .update()
    .await?;
    Ok(())
}

/// GitLab's answer becomes the copy of `page` as it was sent; when a newer
/// change waits, only the slug is taken (the newer change goes to it).
async fn take(page: &WikiPage, answer: &Page) -> laravel::Result<()> {
    let (id, version, now) = (
        page.id.cast_signed(),
        page.version.cast_signed(),
        laravel::now().timestamp(),
    );
    let (slug, title, content, format) = (&answer.slug, &answer.title, &answer.content, &answer.format);
    let taken = db::query!(
        "UPDATE wiki_pages SET slug = {slug}, title = {title}, content = {content}, format = {format},
             sync_state = 'synced', updated_at = {now}
         WHERE id = {id} AND version = {version}"
    )
    .update()
    .await?;
    if taken == 0 {
        db::query!("UPDATE wiki_pages SET slug = {slug}, updated_at = {now} WHERE id = {id}")
            .update()
            .await?;
    }
    Ok(())
}

/// What one pull of a space's wiki did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct PullReport {
    /// Pages GitLab listed.
    pub read: u32,
    /// Pages made in GitLab, new in the platform.
    pub created: u32,
    /// Pages whose title or text changed in GitLab.
    pub changed: u32,
    /// Pages deleted or moved in GitLab, gone from the platform.
    pub removed: u32,
}

/// The stored page GitLab's `page` belongs to: by slug, else a page the
/// platform asked GitLab to create (no slug yet, same slug from its title).
fn matching<'a>(stored: &'a [WikiPage], page: &Page) -> Option<&'a WikiPage> {
    stored
        .iter()
        .find(|row| row.slug.as_deref() == Some(page.slug.as_str()))
        .or_else(|| {
            stored
                .iter()
                .find(|row| row.slug.is_none() && row.sync_state == PENDING && rules::slug_of(&row.title) == page.slug)
        })
}

/// Pulls the GitLab wiki of `space`'s team into the platform.
///
/// # Errors
///
/// `422` for a V3 space (it has no wiki pages, CLS-02.3), when the team
/// is not linked or GitLab is not (correctly) configured, `502` when GitLab does not answer as expected; database
/// errors. Each page is stored on its own: a repeated pull finds the rest.
pub async fn pull(space: &Space) -> laravel::Result<PullReport> {
    super::refuse_secret_space(space)?;
    let link = team_link(space)
        .await?
        .ok_or_else(|| laravel::abort_with(422, "the space's team is not linked to a GitLab group"))?;
    let (_, http) = connect().map_err(|_| laravel::abort_with(422, "GitLab is not configured"))?;
    let pages = rules::pages(&http, link.group_id)
        .await
        .map_err(|failure| laravel::abort_with(502, failure.to_string()))?;
    let stored = WikiPage::query().filter(WikiPage::space_id.eq(space.id)).get().await?;
    let mut report = PullReport::default();
    let (space_id, group, now) = (
        space.id.cast_signed(),
        link.group_id.cast_signed(),
        laravel::now().timestamp(),
    );
    for page in &pages {
        report.read += 1;
        let row = matching(&stored, page);
        let text = row.map(|row| Text {
            title: row.title.clone(),
            content: row.content.clone(),
        });
        let pending = row.is_some_and(|row| row.sync_state == PENDING);
        let (slug, title, content, format) = (&page.slug, &page.title, &page.content, &page.format);
        match (rules::compare(text.as_ref(), pending, page), row) {
            (Pulled::New, _) => {
                report.created += u32::try_from(
                    db::query!(
                        "INSERT INTO wiki_pages
                             (space_id, group_id, slug, title, content, format, version, sync_state,
                              created_at, updated_at)
                         VALUES ({space_id}, {group}, {slug}, {title}, {content}, {format}, 1, 'synced',
                                 {now}, {now})
                         ON CONFLICT (space_id, slug) WHERE slug IS NOT NULL DO NOTHING"
                    )
                    .update()
                    .await?,
                )
                .unwrap_or(0);
            }
            (Pulled::Changed, Some(row)) => {
                let (id, version) = (row.id.cast_signed(), row.version.cast_signed());
                report.changed += u32::try_from(
                    db::query!(
                        "UPDATE wiki_pages SET slug = {slug}, title = {title}, content = {content},
                             format = {format}, version = version + 1, sync_state = 'synced',
                             updated_at = {now}
                         WHERE id = {id} AND version = {version} AND sync_state <> 'pending'"
                    )
                    .update()
                    .await?,
                )
                .unwrap_or(0);
            }
            (Pulled::Waiting, Some(row)) if row.slug.is_none() => {
                let id = row.id.cast_signed();
                db::query!("UPDATE wiki_pages SET slug = {slug}, updated_at = {now} WHERE id = {id} AND slug IS NULL")
                    .update()
                    .await?;
            }
            _ => {}
        }
    }
    let known: Vec<(String, bool)> = stored
        .iter()
        .filter_map(|row| Some((row.slug.clone()?, row.sync_state == PENDING)))
        .collect();
    for slug in rules::gone(&known, &pages) {
        report.removed += u32::try_from(
            db::query!(
                "DELETE FROM wiki_pages WHERE space_id = {space_id} AND slug = {slug} AND sync_state <> 'pending'"
            )
            .update()
            .await?,
        )
        .unwrap_or(0);
    }
    Ok(report)
}

/// The scheduled pull: every space up to V2 whose team is linked and whose
/// wiki is on, only while GitLab is configured. A failing space does not stop the
/// others.
#[derive(Debug, Queueable)]
pub struct PullWikis;

inventory::submit! { crate::outbox::connections::ScheduledFlow { job: "wiki.pull", connection: crate::outbox::connections::GITLAB } }

#[job(name = "wiki.pull", timeout = 4.minutes())]
impl PullWikis {
    async fn handle(self) -> laravel::Result<()> {
        if !crate::outbox::connections::admit("wiki.pull").await {
            return Ok(());
        }
        if connect().is_err() {
            return Ok(());
        }
        let switches = crate::registry::all_switches().await?;
        for space in Space::query().order_by(Space::id).get().await? {
            if !ulb_core::registry::is_on(KEY, Some(space.id), &switches, &crate::registry::depends_on)
                || team_link(&space).await?.is_none()
            {
                continue;
            }
            // GitLab is cleared up to V2: a V3 space is not even read.
            if super::secret_space(&space) {
                continue;
            }
            match pull(&space).await {
                Ok(report) => tracing::info!(
                    space = space.id,
                    read = report.read,
                    created = report.created,
                    changed = report.changed,
                    removed = report.removed,
                    "wiki pull"
                ),
                Err(error) => tracing::warn!(space = space.id, %error, "wiki pull failed"),
            }
        }
        Ok(())
    }
}

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.job(PullWikis).every_minute();
}

inventory::submit! {
    Command {
        bundle: KEY, name: "wiki.sync", method: Method::Post, path: "/api/spaces/{space_id}/wiki/sync", status: 200,
        description: "Pulls the GitLab wiki of the space's team now (it also runs every minute): pages made, \
                      changed or deleted in GitLab appear in the platform. Needs wiki.edit on the space's team.",
        input_schema: || json!({
            "type": "object",
            "properties": { "space_id": { "type": "integer", "minimum": 1 } },
            "required": ["space_id"],
            "additionalProperties": false,
        }),
        run: sync_now,
    }
}
inventory::submit! { CommandSpace { command: "wiki.sync", space: SpaceOf::Path } }

fn sync_now(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = require_visible(call.user.id, call.id("space_id")?).await?;
        require_edit(call.user.id, &space).await?;
        to_json(pull(&space).await?)
    })
}
