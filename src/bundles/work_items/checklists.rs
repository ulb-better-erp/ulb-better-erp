//! Checklists on work items and other artifacts that register them
//! (#23, WI-04). An artifact type joins with a [`ChecklistHost`]: how its
//! space is found (`404` unless the caller sees the artifact) and who may
//! change its checklist. Work items register themselves here.

use std::future::Future;
use std::pin::Pin;

use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ulb_bundle_work_items::checklists::{self as rules, ChecklistError};
use ulb_core::reference::RefId;

use super::{ChecklistEntry, KEY};
use crate::bundles::gitlab_sync::items::{PREFIX, visible_item};
use crate::models::User;
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

/// What [`ChecklistHost::access`] answers: the artifact's space for the
/// switch, and whether the caller may change its checklist.
pub type AccessFuture<'a> = Pin<Box<dyn Future<Output = laravel::Result<Access>> + Send + 'a>>;

/// The caller's access to an artifact's checklist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    /// The space whose switch decides, `None` for none.
    pub space: Option<u64>,
    /// Whether the caller may add, tick and remove entries.
    pub write: bool,
}

/// An artifact type whose artifacts have checklists.
pub struct ChecklistHost {
    /// The artifact prefix, such as `WI`.
    pub prefix: &'static str,
    /// `404` unless the caller sees artifact `number`; else its access.
    pub access: for<'a> fn(&'a User, u64) -> AccessFuture<'a>,
}

inventory::collect!(ChecklistHost);

inventory::submit! { ChecklistHost { prefix: PREFIX, access: work_item_access } }

fn work_item_access(user: &User, number: u64) -> AccessFuture<'_> {
    Box::pin(async move {
        let item = visible_item(user, number).await?;
        Ok(Access {
            space: super::visible_space(user.id, &item).await?.map(|space| space.id),
            write: super::links::may_write(user, &item).await?,
        })
    })
}

/// The artifact in the input, `404` for one without checklists, unknown
/// or hidden.
fn artifact_of(call: &Call) -> laravel::Result<(RefId, &'static ChecklistHost)> {
    let id: RefId = call
        .input
        .get("artifact")
        .and_then(Value::as_str)
        .and_then(|text| text.parse().ok())
        .or_abort(404)?;
    let host = inventory::iter::<ChecklistHost>
        .into_iter()
        .find(|host| host.prefix == id.prefix())
        .or_abort(404)?;
    Ok((id, host))
}

async fn access(call: &Call) -> laravel::Result<(RefId, Access)> {
    let (id, host) = artifact_of(call)?;
    let access = (host.access)(&call.user, id.number()).await?;
    Ok((id, access))
}

fn space_of(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move { Ok(access(call).await?.1.space) })
}

/// One entry as both doors show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntryView {
    pub id: u64,
    pub text: String,
    pub done: bool,
}

/// A checklist with its progress and whether the caller may change it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChecklistView {
    pub artifact: String,
    pub entries: Vec<EntryView>,
    pub done: usize,
    pub total: usize,
    pub may_write: bool,
}

async fn entries(id: &RefId) -> laravel::Result<Vec<ChecklistEntry>> {
    ChecklistEntry::query()
        .filter(ChecklistEntry::artifact_prefix.eq(id.prefix()) & ChecklistEntry::artifact_number.eq(id.number()))
        .order_by(ChecklistEntry::position)
        .order_by(ChecklistEntry::id)
        .get()
        .await
}

/// The checklist of `id`.
///
/// # Errors
///
/// A database error.
pub async fn view(id: &RefId, may_write: bool) -> laravel::Result<ChecklistView> {
    let rows = entries(id).await?;
    let (done, total) = rules::progress(rows.iter().map(|row| row.done));
    Ok(ChecklistView {
        artifact: id.to_string(),
        entries: rows
            .into_iter()
            .map(|row| EntryView {
                id: row.id,
                text: row.text,
                done: row.done,
            })
            .collect(),
        done,
        total,
        may_write,
    })
}

/// The checklist of work item `number` for the full page; `None` unless
/// `user` sees it.
///
/// # Errors
///
/// A database error.
pub async fn of_work_item(user: &User, number: u64) -> laravel::Result<ChecklistView> {
    let id = crate::bundles::gitlab_sync::items::ref_id(number)?;
    let access = work_item_access(user, number).await?;
    view(&id, access.write).await
}

fn refused(error: ChecklistError) -> laravel::Error {
    laravel::abort_with(422, error.to_string())
}

fn forbid_unless(write: bool) -> laravel::Result<()> {
    laravel::abort_unless(write, 403)
}

fn schema(extra: Value, required: &[&str]) -> Value {
    let mut properties = json!({ "artifact": { "type": "string", "description": "Artifact ID such as WI-405" } });
    if let (Some(target), Some(extra)) = (properties.as_object_mut(), extra.as_object()) {
        target.extend(extra.clone());
    }
    let mut needed = vec!["artifact"];
    needed.extend_from_slice(required);
    json!({ "type": "object", "properties": properties, "required": needed, "additionalProperties": false })
}

fn entry_schema(extra: Value, required: &[&str]) -> Value {
    let mut extra = extra;
    if let Some(object) = extra.as_object_mut() {
        object.insert("entry_id".to_owned(), json!({ "type": "integer", "minimum": 1 }));
    }
    let mut needed = vec!["entry_id"];
    needed.extend_from_slice(required);
    schema(extra, &needed)
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.checklists.show", method: Method::Get, path: "/api/checklists/{artifact}",
        status: 200,
        description: "The checklist of an artifact (work items, and other types that register checklists): \
            entries in order with their done mark, progress and whether the caller may change it.",
        input_schema: || schema(json!({}), &[]), run: show,
    }
}
inventory::submit! { CommandSpace { command: "work_items.checklists.show", space: SpaceOf::Object(space_of) } }
inventory::submit! {
    ShowsNoPersons { command: "work_items.checklists.show", reason: "checklist entries: texts and done marks (#23)" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.checklists.store", method: Method::Post, path: "/api/checklists/{artifact}",
        status: 201,
        description: "Adds an entry at the end of an artifact's checklist (one line, at most 500 characters, at \
            most 100 entries). For a work item it needs gitlab_sync.items.write on its unit.",
        input_schema: || schema(
            json!({ "text": { "type": "string", "minLength": 1, "maxLength": rules::MAX_TEXT_CHARS } }),
            &["text"],
        ),
        run: store,
    }
}
inventory::submit! { CommandSpace { command: "work_items.checklists.store", space: SpaceOf::Object(space_of) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.checklists.update", method: Method::Patch,
        path: "/api/checklists/{artifact}/{entry_id}", status: 200,
        description: "Ticks or unticks an entry of an artifact's checklist, or changes its text.",
        input_schema: || entry_schema(
            json!({
                "text": { "type": "string", "minLength": 1, "maxLength": rules::MAX_TEXT_CHARS },
                "done": { "type": "boolean" },
            }),
            &[],
        ),
        run: update,
    }
}
inventory::submit! { CommandSpace { command: "work_items.checklists.update", space: SpaceOf::Object(space_of) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.checklists.destroy", method: Method::Delete,
        path: "/api/checklists/{artifact}/{entry_id}", status: 200,
        description: "Removes an entry of an artifact's checklist.",
        input_schema: || entry_schema(json!({}), &[]), run: destroy,
    }
}
inventory::submit! { CommandSpace { command: "work_items.checklists.destroy", space: SpaceOf::Object(space_of) } }

fn show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (id, access) = access(&call).await?;
        to_json(view(&id, access.write).await?)
    })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    text: Option<String>,
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (id, access) = access(&call).await?;
        forbid_unless(access.write)?;
        let input: StoreInput = call.input()?;
        let text = rules::check_text(input.text.as_deref().unwrap_or_default()).map_err(refused)?;
        let entry = laravel::db::transaction(async |_| {
            let rows = entries(&id).await?;
            rules::check_room(rows.len()).map_err(refused)?;
            let position = rows.iter().map(|row| row.position).max().map_or(0, |last| last + 1);
            laravel::model::create!(ChecklistEntry {
                artifact_prefix: id.prefix(),
                artifact_number: id.number(),
                position: position,
                text: text.clone(),
                done: false
            })
            .await
        })
        .await?;
        to_json(EntryView {
            id: entry.id,
            text: entry.text,
            done: entry.done,
        })
    })
}

#[derive(Debug, Deserialize)]
struct UpdateInput {
    text: Option<String>,
    done: Option<bool>,
}

async fn entry_of(call: &Call, id: &RefId) -> laravel::Result<ChecklistEntry> {
    ChecklistEntry::find(call.id("entry_id")?)
        .await?
        .filter(|entry| entry.artifact_prefix == id.prefix() && entry.artifact_number == id.number())
        .or_abort(404)
}

fn update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (id, access) = access(&call).await?;
        forbid_unless(access.write)?;
        let mut entry = entry_of(&call, &id).await?;
        let input: UpdateInput = call.input()?;
        let text = match input.text.as_deref() {
            Some(text) => rules::check_text(text).map_err(refused)?,
            None => entry.text.clone(),
        };
        let done = input.done.unwrap_or(entry.done);
        laravel::model::update!(entry { text: text, done: done }).await?;
        to_json(EntryView {
            id: entry.id,
            text: entry.text,
            done: entry.done,
        })
    })
}

fn destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (id, access) = access(&call).await?;
        forbid_unless(access.write)?;
        let entry = entry_of(&call, &id).await?;
        ChecklistEntry::query()
            .filter(ChecklistEntry::id.eq(entry.id))
            .delete()
            .await?;
        Ok(json!({ "deleted": entry.id }))
    })
}
