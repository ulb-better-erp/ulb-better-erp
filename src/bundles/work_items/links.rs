//! Links between work items (#23, WI-05): blocks, is blocked by, relates
//! to, as in GitLab. Both ends must be visible to the caller; a link to a
//! hidden work item is left out of every answer. Changing the links of a
//! work item needs `gitlab_sync.items.write` on its unit.

use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ulb_bundle_work_items::links::{self as rules, LinkError, LinkKind, Row, Stored};

use super::commands::item_space;
use super::{KEY, WorkItemLink};
use crate::bundles::gitlab_sync::ITEMS_WRITE;
use crate::bundles::gitlab_sync::items::{PREFIX, visible_item};
use crate::bundles::gitlab_sync::models::WorkItem;
use crate::models::User;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json};

/// A link as one side sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkView {
    pub id: u64,
    /// `blocks`, `is_blocked_by` or `relates_to`, seen from this item.
    pub kind: &'static str,
    /// `WI-<n>` of the other item.
    pub other: String,
    pub other_number: u64,
    pub other_title: String,
    pub other_state: String,
}

/// The links of a work item and whether an open item blocks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Links {
    pub links: Vec<LinkView>,
    pub blocked: bool,
}

fn row_of(link: &WorkItemLink) -> Option<Row> {
    Some(Row {
        from: link.from_item_id,
        to: link.to_item_id,
        kind: Stored::parse(&link.kind)?,
    })
}

async fn rows_touching(item: u64) -> laravel::Result<Vec<WorkItemLink>> {
    WorkItemLink::query()
        .filter(WorkItemLink::from_item_id.eq(item) | WorkItemLink::to_item_id.eq(item))
        .order_by(WorkItemLink::id)
        .get()
        .await
}

/// The links of `item` whose other end `user` sees.
///
/// # Errors
///
/// A database error.
pub async fn links_of(user: &User, item: &WorkItem) -> laravel::Result<Links> {
    let mut links = Vec::new();
    for link in rows_touching(item.id).await? {
        let Some((other, kind)) = row_of(&link).and_then(|row| rules::seen_from(item.id, row)) else {
            continue;
        };
        let Ok(other) = visible_item(user, other).await else {
            continue;
        };
        links.push(LinkView {
            id: link.id,
            kind: kind.key(),
            other: format!("{PREFIX}-{}", other.id),
            other_number: other.id,
            other_title: other.title,
            other_state: other.state,
        });
    }
    // Whether an open work item blocks it, visible or not: the hint tells
    // only that it waits.
    let blocked = blocked_among(&[item.id]).await?.contains(&item.id);
    Ok(Links { links, blocked })
}

/// The work items among `items` that an open work item blocks (the hint
/// on their cards).
///
/// # Errors
///
/// A database error.
pub async fn blocked_among(items: &[u64]) -> laravel::Result<std::collections::BTreeSet<u64>> {
    let links = WorkItemLink::query()
        .filter(WorkItemLink::to_item_id.is_in(items) & WorkItemLink::kind.eq(Stored::Blocks.key()))
        .get()
        .await?;
    let blockers: Vec<u64> = links.iter().map(|link| link.from_item_id).collect();
    let open: std::collections::BTreeSet<u64> = WorkItem::query()
        .filter(WorkItem::id.is_in(&blockers))
        .get()
        .await?
        .into_iter()
        .filter(|blocker| rules::is_blocked([blocker.state.as_str()]))
        .map(|blocker| blocker.id)
        .collect();
    Ok(links
        .iter()
        .filter(|link| open.contains(&link.from_item_id))
        .map(|link| link.to_item_id)
        .collect())
}

/// `404` unless `user` sees `item`'s unit, `403` without
/// [`ITEMS_WRITE`] there.
///
/// # Errors
///
/// As above; a database error.
pub async fn require_write(user: &User, item: &WorkItem) -> laravel::Result<()> {
    let tree = crate::org::load_tree().await?;
    crate::roles::require(user.id, &tree, ITEMS_WRITE, item.org_unit_id).await?;
    Ok(())
}

/// Whether `user` may change `item`'s links and checklist.
///
/// # Errors
///
/// A database error.
pub async fn may_write(user: &User, item: &WorkItem) -> laravel::Result<bool> {
    let tree = crate::org::load_tree().await?;
    Ok(crate::roles::actor(user.id)
        .await?
        .holds(&tree, ITEMS_WRITE, item.org_unit_id))
}

fn refused(error: LinkError) -> laravel::Error {
    laravel::abort_with(error.status(), error.to_string())
}

fn item_schema(extra: Value, required: &[&str]) -> Value {
    let mut properties = json!({ "item_id": { "type": "integer", "minimum": 1 } });
    if let (Some(target), Some(extra)) = (properties.as_object_mut(), extra.as_object()) {
        target.extend(extra.clone());
    }
    let mut needed = vec!["item_id"];
    needed.extend_from_slice(required);
    json!({ "type": "object", "properties": properties, "required": needed, "additionalProperties": false })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.links.index", method: Method::Get, path: "/api/work-items/{item_id}/links",
        status: 200,
        description: "The links of a work item to other work items the caller sees: blocks, is_blocked_by or \
            relates_to, with the other item's title and state; `blocked` tells whether an open item blocks it.",
        input_schema: || item_schema(json!({}), &[]), run: index,
    }
}
inventory::submit! { CommandSpace { command: "work_items.links.index", space: SpaceOf::Object(item_space) } }
inventory::submit! {
    ShowsNoPersons { command: "work_items.links.index", reason: "links between work items: IDs, titles, states (#23)" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.links.store", method: Method::Post, path: "/api/work-items/{item_id}/links",
        status: 201,
        description: "Links a work item to another one the caller sees (`to`: its number): kind blocks, \
            is_blocked_by or relates_to. At most 50 links per work item; no block both ways. Needs \
            gitlab_sync.items.write on the work item's unit.",
        input_schema: || item_schema(
            json!({
                "to": { "type": "integer", "minimum": 1 },
                "kind": { "type": "string", "enum": ["blocks", "is_blocked_by", "relates_to"] },
            }),
            &["to", "kind"],
        ),
        run: store,
    }
}
inventory::submit! { CommandSpace { command: "work_items.links.store", space: SpaceOf::Object(item_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.links.destroy", method: Method::Delete,
        path: "/api/work-items/{item_id}/links/{link_id}", status: 200,
        description: "Removes a link of a work item. Needs gitlab_sync.items.write on the work item's unit.",
        input_schema: || item_schema(json!({ "link_id": { "type": "integer", "minimum": 1 } }), &["link_id"]),
        run: destroy,
    }
}
inventory::submit! { CommandSpace { command: "work_items.links.destroy", space: SpaceOf::Object(item_space) } }

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        to_json(links_of(&call.user, &item).await?)
    })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    to: u64,
    kind: String,
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        require_write(&call.user, &item).await?;
        let input: StoreInput = call.input()?;
        let kind = LinkKind::parse(&input.kind).ok_or_else(|| refused(LinkError::UnknownKind))?;
        // Unknown and hidden look alike.
        let other = visible_item(&call.user, input.to)
            .await
            .map_err(|_| laravel::abort_with(422, "Kein sichtbares Arbeitspaket mit dieser Nummer."))?;
        let row = rules::row(item.id, other.id, kind).map_err(refused)?;
        let id = laravel::db::transaction(async |_| {
            let existing: Vec<Row> = rows_touching(item.id).await?.iter().filter_map(row_of).collect();
            rules::check_new(&existing, row).map_err(refused)?;
            let link = laravel::model::create!(WorkItemLink {
                from_item_id: row.from,
                to_item_id: row.to,
                kind: row.kind.key()
            })
            .await?;
            Ok::<_, laravel::Error>(link.id)
        })
        .await?;
        let links = links_of(&call.user, &item).await?;
        let link = links.links.into_iter().find(|link| link.id == id);
        to_json(link)
    })
}

fn destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        require_write(&call.user, &item).await?;
        let link = WorkItemLink::find(call.id("link_id")?)
            .await?
            .filter(|link| link.from_item_id == item.id || link.to_item_id == item.id)
            .or_abort(404)?;
        WorkItemLink::query()
            .filter(WorkItemLink::id.eq(link.id))
            .delete()
            .await?;
        Ok(json!({ "deleted": link.id }))
    })
}
