//! Work items stored in GitLab (#19, GRD-07, GRD-08, GRD-09, ANF-09): the
//! artifact type `WI`, who sees and changes a work item, and the commands
//! over REST and MCP. A work item belongs to the organisation unit linked
//! to the GitLab team group whose project holds its issue. The platform
//! writes through the outbox (`sync.rs`); GitLab's answer and the periodic
//! pull update the read model. The rules are `ulb_bundle_gitlab_sync::items`.

use std::collections::BTreeSet;

use laravel::db;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;
use ulb_bundle_gitlab_sync::items::{self as rules, Change, Snapshot, State};
use ulb_core::InformationClass;
use ulb_core::events::{self as events, Actor, NewEvent};
use ulb_core::org::UnitId;
use ulb_core::reference::RefId;

use super::commands::fetch_structure;
use super::models::{GitLabGroupLink, WorkItem};
use super::sync::{CREATE_KIND, UPDATE_KIND};
use super::{ITEMS_WRITE, KEY};
use crate::events::log::owners::OwnedType;
use crate::models::User;
use crate::org::load_tree;
use crate::references::{ArtifactType, Badge, Lookup, ResolveFuture};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

/// Prefix of work item IDs.
pub const PREFIX: &str = "WI";

/// Most work items one list answer holds; `before` pages further.
pub const PAGE: u64 = 100;

inventory::submit! {
    ArtifactType {
        prefix: PREFIX,
        bundle: KEY,
        label: "Arbeitspaket",
        class: InformationClass::V2,
        resolve,
    }
}

// A work item belongs to its team's unit (#207): an unlinked GitLab name
// in its history is shown to whoever sees that unit's persons.
inventory::submit! {
    OwnedType {
        prefix: PREFIX,
        owner: |number| Box::pin(async move {
            Ok(WorkItem::find(number).await?.map(|item| item.org_unit_id))
        }),
    }
}

/// The units whose work items `user_id` sees: the units of the chart they
/// can see (`OrgTree::can_see`), without the ones hidden by a V4 flag
/// (#116).
async fn visible_units(user_id: u64, units: &[UnitId]) -> laravel::Result<BTreeSet<UnitId>> {
    let tree = load_tree().await?;
    let own = crate::org::units_of(user_id).await?;
    let hidden = crate::org::hidden_by_flag(user_id).await?;
    Ok(units
        .iter()
        .copied()
        .filter(|unit| tree.can_see(&own, *unit) && !hidden.contains(unit))
        .collect())
}

fn resolve(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        let items = WorkItem::query()
            .filter(WorkItem::id.is_in(&lookup.numbers))
            .get()
            .await?;
        let units: Vec<UnitId> = items.iter().map(|item| item.org_unit_id).collect();
        let visible = visible_units(lookup.user_id, &units).await?;
        Ok(items
            .into_iter()
            .filter(|item| visible.contains(&item.org_unit_id))
            .map(|item| {
                let state = if item.state == State::Closed.as_str() {
                    "erledigt"
                } else {
                    "offen"
                };
                let badge = Badge {
                    summary: format!("Arbeitspaket von ORG-{}, {state}", item.org_unit_id),
                    url: format!("/references/{PREFIX}-{}", item.id),
                    class: InformationClass::V2,
                    title: item.title,
                    // A work item belongs to a unit, not to a space.
                    space: None,
                };
                (item.id, badge)
            })
            .collect())
    })
}

/// A work item as both doors show it. No person: who did what is in its
/// history (`events.history`), under the history's rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ItemView {
    /// `WI-<n>`.
    pub id: String,
    /// The number `n`.
    pub number: u64,
    /// The owning unit.
    pub org_unit_id: u64,
    /// Title, as GitLab last showed it.
    pub title: String,
    /// `opened` or `closed`.
    pub state: String,
    /// `pending` while a change waits for GitLab, `synced`, or `failed`.
    pub sync_state: String,
    /// The GitLab project.
    pub project_id: u64,
    /// The issue's number in its project, once it exists.
    pub iid: Option<u64>,
    /// Link to the issue in GitLab: description, discussion, merge
    /// requests and diffs are read there (ANF-09).
    pub web_url: Option<String>,
}

impl From<WorkItem> for ItemView {
    fn from(item: WorkItem) -> Self {
        Self {
            id: format!("{PREFIX}-{}", item.id),
            number: item.id,
            org_unit_id: item.org_unit_id,
            title: item.title,
            state: item.state,
            sync_state: item.sync_state,
            project_id: item.gitlab_project_id,
            iid: item.gitlab_iid,
            web_url: item.web_url,
        }
    }
}

/// What the read model keeps of `item`, as its history records it.
#[must_use]
pub fn snapshot(item: &WorkItem) -> Snapshot {
    Snapshot {
        title: item.title.clone(),
        state: State::parse(&item.state).unwrap_or(State::Opened),
    }
}

/// The ID of work item `number`.
///
/// # Errors
///
/// `500` for 0 (no stored row has it).
pub fn ref_id(number: u64) -> laravel::Result<RefId> {
    RefId::new(PREFIX, number).map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// Appends an event of the platform's own (`source` `platform`); a refusal
/// of the log is a programming error.
///
/// # Errors
///
/// `500` when the log refuses it; database errors.
pub async fn record(
    number: u64,
    actor: Actor,
    action: &str,
    before: Option<&Snapshot>,
    after: &Snapshot,
) -> laravel::Result<()> {
    let event = NewEvent {
        artifact: ref_id(number)?,
        actor,
        action: action.to_owned(),
        source: events::PLATFORM.to_owned(),
        occurred_at_ms: None,
        external_id: None,
        before: before.map(Snapshot::to_value),
        after: Some(after.to_value()),
        scope: None,
    };
    append(event).await
}

/// Appends `event`; a refusal of the log is a programming error.
///
/// # Errors
///
/// `500` when the log refuses it; database errors.
pub async fn append(event: NewEvent) -> laravel::Result<()> {
    crate::events::log::append(event)
        .await?
        .map(|_| ())
        .map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// The unit in the input, `404` unless the caller sees it.
fn unit_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let unit = call.id("org_unit_id")?;
        let known = crate::org::OrgUnit::find(unit).await?.is_some();
        laravel::abort_unless(known && !visible_units(call.user.id, &[unit]).await?.is_empty(), 404)?;
        Ok(None)
    })
}

/// The work item in the path, `404` unless the caller sees it.
pub(super) fn item_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        visible_item(&call.user, call.id("item_id")?).await?;
        Ok(None)
    })
}

/// Work item `number`, `404` unless `user` sees it.
pub async fn visible_item(user: &User, number: u64) -> laravel::Result<WorkItem> {
    let item = WorkItem::find(number).await?.or_abort(404)?;
    laravel::abort_if(visible_units(user.id, &[item.org_unit_id]).await?.is_empty(), 404)?;
    crate::v4_flags::ensure_visible(user.id, PREFIX, item.id).await?;
    Ok(item)
}

/// `status` with `message` unless `condition` holds.
fn refuse_unless(condition: bool, status: u16, message: &str) -> laravel::Result<()> {
    if condition {
        Ok(())
    } else {
        Err(laravel::abort_with(status, message))
    }
}

/// `404` unless `user` sees `unit`, `403` without [`ITEMS_WRITE`] there.
async fn require_write(user: &User, unit: UnitId) -> laravel::Result<()> {
    let tree = load_tree().await?;
    crate::roles::require(user.id, &tree, ITEMS_WRITE, unit).await?;
    Ok(())
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.items.index", method: Method::Get,
        path: "/api/org/units/{org_unit_id}/work-items", status: 200,
        description: "The work items of an organisation unit, newest first, 100 per page (`before`: the number \
                      to continue below): title, state, sync state and the link to the GitLab issue.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "org_unit_id": { "type": "integer", "minimum": 1 },
                "before": { "type": "integer", "minimum": 1 },
            },
            "required": ["org_unit_id"],
        }),
        run: items_index,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.items.index", space: SpaceOf::Object(unit_space) } }
inventory::submit! {
    ShowsNoPersons {
        command: "gitlab_sync.items.index",
        reason: "work items of a unit: titles, states, GitLab links, no persons (#19)",
    }
}

fn items_index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let unit = call.id("org_unit_id")?;
        let before = call
            .input
            .get("before")
            .and_then(|value| value.as_u64().or_else(|| value.as_str()?.parse().ok()))
            .map_or(i64::MAX, |before| i64::try_from(before).unwrap_or(i64::MAX))
            .cast_unsigned();
        let items = WorkItem::query()
            .filter(WorkItem::org_unit_id.eq(unit) & WorkItem::id.lt(before))
            .order_by(WorkItem::id.desc())
            .limit(PAGE)
            .get()
            .await?;
        let items = crate::v4_flags::retain_visible(call.user.id, PREFIX, items, |item| item.id).await?;
        let views: Vec<ItemView> = items.into_iter().map(ItemView::from).collect();
        Ok(json!({ "items": views }))
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.items.show", method: Method::Get, path: "/api/work-items/{item_id}",
        status: 200,
        description: "One work item: title, state, sync state and the link to its GitLab issue, where description, \
                      discussion, merge requests and diffs are read.",
        input_schema: || json!({
            "type": "object",
            "properties": { "item_id": { "type": "integer", "minimum": 1 } },
            "required": ["item_id"],
        }),
        run: items_show,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.items.show", space: SpaceOf::Object(item_space) } }
inventory::submit! {
    ShowsNoPersons {
        command: "gitlab_sync.items.show",
        reason: "one work item: title, state, GitLab link, no persons (#19)",
    }
}

fn items_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        to_json(ItemView::from(item))
    })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    org_unit_id: u64,
    project_id: u64,
    /// A blank title arrives as `null` (empty strings become null).
    title: Option<String>,
    /// The artifact the work item is made from, such as `TK-12` (WI-06).
    #[serde(default)]
    from: Option<String>,
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.items.store", method: Method::Post, path: "/api/work-items", status: 201,
        description: "Creates a work item of a team unit in one of its GitLab projects. It is stored in GitLab: the \
                      answer is `pending` until the issue exists there. Needs gitlab_sync.items.write on the unit.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "org_unit_id": { "type": "integer", "minimum": 1 },
                "project_id": { "type": "integer", "minimum": 1 },
                "title": { "type": "string", "minLength": 1, "maxLength": rules::MAX_TITLE },
                "from": { "type": "string", "maxLength": 22 },
            },
            "required": ["org_unit_id", "project_id", "title"],
        }),
        run: items_store,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.items.store", space: SpaceOf::Object(unit_space) } }

fn items_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        require_write(&call.user, input.org_unit_id).await?;
        let title = rules::check_title(input.title.as_deref().unwrap_or_default())
            .map_err(|problem| laravel::abort_with(422, problem))?;
        let linked = GitLabGroupLink::query()
            .filter(GitLabGroupLink::org_unit_id.eq(input.org_unit_id) & GitLabGroupLink::level.eq("team"))
            .first()
            .await?;
        refuse_unless(linked.is_some(), 422, "the unit is not linked to a GitLab team group")?;
        let links = super::commands::stored_links().await?;
        let structure = fetch_structure().await?.with_links(&links);
        refuse_unless(
            rules::owner(&structure, input.project_id) == Some(input.org_unit_id),
            422,
            "the project is not one of the unit's team in GitLab",
        )?;
        let source = match input.from.as_deref() {
            Some(from) => Some(made_from(call.user.id, from).await?),
            None => None,
        };
        let user = call.user.id;
        let item = db::transaction(async |_| {
            let item = laravel::model::create!(WorkItem {
                org_unit_id: input.org_unit_id,
                gitlab_project_id: input.project_id,
                title: title.clone(),
                state: State::Opened.as_str(),
                sync_state: "pending"
            })
            .await?;
            let key = format!("{CREATE_KIND}:{PREFIX}-{}", item.id);
            crate::outbox::record(CREATE_KIND, &key, &json!({ "item": item.id })).await?;
            record(item.id, Actor::Account(user), "created", None, &snapshot(&item)).await?;
            if let Some(source) = &source {
                crate::references::link_derived(user, &ref_id(item.id)?, source).await?;
            }
            Ok::<_, laravel::Error>(item)
        })
        .await?;
        to_json(ItemView::from(item))
    })
}

/// The artifact `from` names, if `user_id` sees it; unknown, hidden and
/// malformed IDs look alike (`422`).
async fn made_from(user_id: u64, from: &str) -> laravel::Result<RefId> {
    let refused = || laravel::abort_with(422, "from: no visible artifact with this ID");
    let id: RefId = from.trim().parse().map_err(|_| refused())?;
    crate::references::resolve_one(user_id, &id)
        .await?
        .ok_or_else(refused)?;
    Ok(id)
}

inventory::submit! {
    Command {
        bundle: KEY, name: "gitlab_sync.items.update", method: Method::Patch, path: "/api/work-items/{item_id}",
        status: 202,
        description: "Changes a work item's title or state (opened, closed) in GitLab. Accepted: the work item is \
                      `pending` until GitLab took the change, then shows GitLab's answer. Needs \
                      gitlab_sync.items.write on its unit.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "item_id": { "type": "integer", "minimum": 1 },
                "title": { "type": "string", "minLength": 1, "maxLength": rules::MAX_TITLE },
                "state": { "type": "string", "enum": ["opened", "closed"] },
            },
            "required": ["item_id"],
        }),
        run: items_update,
    }
}
inventory::submit! { CommandSpace { command: "gitlab_sync.items.update", space: SpaceOf::Object(item_space) } }

fn items_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        require_write(&call.user, item.org_unit_id).await?;
        let change: Change = call.input()?;
        let change = change.checked().map_err(|problem| laravel::abort_with(422, problem))?;
        let user = call.user.id;
        let item = db::transaction(async |_| queue_change(item, user, &change).await).await?;
        to_json(ItemView::from(item))
    })
}

/// Sends `change` of `item` to GitLab through the outbox for account
/// `user_id`: the work item is `pending` until GitLab took it. The caller
/// checked the right and runs it in its transaction (the board's move).
///
/// # Errors
///
/// `409` while the work item is not in GitLab yet; database errors.
pub async fn queue_change(mut item: WorkItem, user_id: u64, change: &Change) -> laravel::Result<WorkItem> {
    refuse_unless(
        item.gitlab_iid.is_some(),
        409,
        "the work item is not in GitLab yet: change it once it is",
    )?;
    // Every request is a change of its own: two equal requests are two
    // changes in the history, as in GitLab.
    let key = format!("{UPDATE_KIND}:{PREFIX}-{}:{}", item.id, laravel::str::uuid7());
    let payload = json!({ "item": item.id, "user": user_id, "change": change });
    crate::outbox::record(UPDATE_KIND, &key, &payload).await?;
    laravel::model::update!(item { sync_state: "pending" }).await?;
    Ok(item)
}
