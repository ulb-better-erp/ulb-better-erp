//! The bundle's commands over REST and MCP: the files of a work item and
//! attaching one. The card list and the full page read with the same
//! functions (`page.rs`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_files::{self as file_rules, MAX_API_BYTES, MAX_NAME_BYTES};

use super::{KEY, attach, files_of, files_space, visible_space};
use crate::bundles::gitlab_sync::items::visible_item;
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn item_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn index_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "item_id": item_property() },
        "required": ["item_id"],
        "additionalProperties": false,
    })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "item_id": item_property(),
            "name": { "type": "string", "minLength": 1, "maxLength": MAX_NAME_BYTES },
            "content": {
                "type": "string",
                "contentEncoding": "base64",
                "description": format!("The file's bytes as standard base64, at most {MAX_API_BYTES} bytes decoded"),
            },
        },
        "required": ["item_id", "name", "content"],
        "additionalProperties": false,
    })
}

/// The team's space of the work item in the input, `None` without one the
/// caller sees; `404` unless the caller sees the work item. The bundle's
/// switch for that space decides.
pub(super) fn item_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        Ok(visible_space(call.user.id, &item).await?.map(|space| space.id))
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.files.index", method: Method::Get, path: "/api/work-items/{item_id}/files",
        status: 200,
        description: "The files attached to a work item, newest first: name, size, type, time and download link. \
            They lie in the space of the work item's team; 409 if the team has no space or files are off there.",
        input_schema: index_schema, run: index,
    }
}
inventory::submit! { CommandSpace { command: "work_items.files.index", space: SpaceOf::Object(item_space) } }
inventory::submit! {
    ShowsNoPersons {
        command: "work_items.files.index",
        reason: "files of a work item: names, sizes, types, times, no uploader (#22)",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "work_items.files.store", method: Method::Post, path: "/api/work-items/{item_id}/files",
        status: 201,
        description: "Attaches a file to a work item: name and content as base64 (at most 1 MiB). It is stored in \
            the space of the work item's team with origin work-item. Needs files.upload on the team.",
        input_schema: store_schema, run: store,
    }
}
inventory::submit! { CommandSpace { command: "work_items.files.store", space: SpaceOf::Object(item_space) } }

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        Ok(json!({ "files": files_of(call.user.id, &item).await? }))
    })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    name: String,
    content: String,
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let item = visible_item(&call.user, call.id("item_id")?).await?;
        let input: StoreInput = call.input()?;
        // Space and right come first: nothing about the content is told
        // to who may not attach.
        crate::bundles::files::require_upload(call.user.id, &files_space(call.user.id, &item).await?).await?;
        let bytes = file_rules::decode(&input.content).map_err(|error| {
            let status = if matches!(error, file_rules::FileError::TooLargeForApi) {
                413
            } else {
                422
            };
            laravel::abort_with(status, error.to_string())
        })?;
        to_json(attach(call.user.id, &item, &input.name, bytes).await?)
    })
}
