//! The commands of the bundle `penpot-link`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_penpot_link::{MAX_TITLE_CHARS, MAX_URL_CHARS};

use super::{KEY, destroy, list, store};
use crate::bundles::requirements::readable_space;
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn list_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "requirement_id": id_property() },
        "required": ["requirement_id"],
        "additionalProperties": false,
    })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "requirement_id": id_property(),
            "url": { "type": "string", "minLength": 1, "maxLength": MAX_URL_CHARS,
                     "description": "A workspace or view link of a design in our Penpot, with its file-id" },
            "title": { "type": "string", "minLength": 1, "maxLength": MAX_TITLE_CHARS },
            "preview_file_id": { "type": ["integer", "null"], "minimum": 1,
                                 "description": "An image file of the requirement's space shown as preview" },
        },
        "required": ["requirement_id", "url", "title"],
        "additionalProperties": false,
    })
}

fn destroy_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "requirement_id": id_property(), "link_id": id_property() },
        "required": ["requirement_id", "link_id"],
        "additionalProperties": false,
    })
}

/// The space of the requirement for whoever reads it; `404` alike for an
/// unknown one and one the caller may not read.
fn requirement_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move { Ok(Some(readable_space(call.user.id, call.id("requirement_id")?).await?)) })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "penpot_link.list", method: Method::Get,
        path: "/api/requirements/{requirement_id}/penpot-links", status: 200,
        description: "The Penpot designs a requirement links to: URL, title and preview image; whether the caller \
            may change them and the Penpot host new links must point to. 404 if the caller may not read the \
            requirement.",
        input_schema: list_schema, run: run_list,
    }
}
inventory::submit! { CommandSpace { command: "penpot_link.list", space: SpaceOf::Object(requirement_space) } }
inventory::submit! {
    ShowsNoPersons {
        command: "penpot_link.list",
        reason: "a link names a design's URL, title and preview, never an account",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "penpot_link.store", method: Method::Post,
        path: "/api/requirements/{requirement_id}/penpot-links", status: 201,
        description: "Links a requirement with a Penpot design of our instance: its URL (with file-id), a title \
            and optionally an image file of the space as preview. Penpot's content is not copied. Needs \
            requirements.write on the space's team; 422 names every problem.",
        input_schema: store_schema, run: run_store,
    }
}
inventory::submit! { CommandSpace { command: "penpot_link.store", space: SpaceOf::Object(requirement_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "penpot_link.destroy", method: Method::Delete,
        path: "/api/requirements/{requirement_id}/penpot-links/{link_id}", status: 200,
        description: "Removes a Penpot link of a requirement; the design and the preview file stay. Needs \
            requirements.write on the space's team. Answers the remaining links.",
        input_schema: destroy_schema, run: run_destroy,
    }
}
inventory::submit! { CommandSpace { command: "penpot_link.destroy", space: SpaceOf::Object(requirement_space) } }

fn run_list(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(list(call.user.id, call.id("requirement_id")?).await?) })
}

/// Empty strings arrive as `null` (the framework); the rules then name them.
#[derive(Debug, Deserialize)]
struct StoreInput {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    preview_file_id: Option<u64>,
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        to_json(
            store(
                call.user.id,
                call.id("requirement_id")?,
                input.url.as_deref().unwrap_or_default(),
                input.title.as_deref().unwrap_or_default(),
                input.preview_file_id,
            )
            .await?,
        )
    })
}

fn run_destroy(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(destroy(call.user.id, call.id("requirement_id")?, call.id("link_id")?).await?) })
}
