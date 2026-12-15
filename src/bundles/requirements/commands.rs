//! The commands of the bundle `requirements`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`). The pages read with the
//! same functions (`page.rs`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_requirements::{
    MAX_HEADING_CHARS, MAX_IMAGES, MAX_LABEL_CHARS, MAX_MARKERS, MAX_SECTIONS, MAX_TEXT_CHARS, MAX_TITLE_CHARS,
};

use super::{KEY, create, index, show, update, visible};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn sections_property() -> Value {
    json!({
        "type": "array",
        "maxItems": MAX_SECTIONS,
        "description": format!(
            "The sections in ascending order of key: {{key: \"1\" or \"2.1\" (up to 3 levels), heading (at most \
             {MAX_HEADING_CHARS} characters), text (at most {MAX_TEXT_CHARS}), images: [{{file_id: a file of the \
             space, alt: what it shows (at most {MAX_LABEL_CHARS}), markers: [{{shape: arrow, circle or rect, \
             from: {{x, y}}, to: {{x, y}}, label}}]}}]}}. Coordinates are per mille of the image (0 to 1000); at \
             most {MAX_IMAGES} images per section, {MAX_MARKERS} markers per image."
        ),
        "items": { "type": "object" },
    })
}

fn title_property() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": MAX_TITLE_CHARS })
}

fn space_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space_id": id_property() },
        "required": ["space_id"],
        "additionalProperties": false,
    })
}

fn all_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space_id": id_property(), "title": title_property(), "sections": sections_property() },
        "required": ["space_id", "title", "sections"],
        "additionalProperties": false,
    })
}

fn show_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "requirement_id": id_property(),
            "version": { "type": "integer", "minimum": 1, "description": "A version number; default the newest" },
        },
        "required": ["requirement_id"],
        "additionalProperties": false,
    })
}

fn update_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "requirement_id": id_property(),
            "base_version": {
                "type": "integer", "minimum": 1,
                "description": "The newest version the change was made on; 409 if another was saved since",
            },
            "title": title_property(),
            "sections": sections_property(),
        },
        "required": ["requirement_id", "base_version", "title", "sections"],
        "additionalProperties": false,
    })
}

/// The space of the requirement in the input; `404` alike for an unknown
/// one and one the caller may not see, before the switch check.
fn requirement_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let (_, space) = visible(call.user.id, call.id("requirement_id")?).await?;
        Ok(Some(space.id))
    })
}

const NO_PERSONS: &str = "requirements name spaces, titles, sections and version numbers, never an account; \
    approvers are shown by approvals.show under its rules";

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.index", method: Method::Get, path: "/api/requirements", status: 200,
        description: "Lists the requirements (REQ-…) of every space the caller sees, newest change first (at most \
            200): title, space, newest and released version.",
        input_schema: all_schema, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "requirements.index", space: SpaceOf::Instance } }
inventory::submit! { ShowsNoPersons { command: "requirements.index", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.space", method: Method::Get, path: "/api/spaces/{space_id}/requirements",
        status: 200,
        description: "Lists the requirements of one space, newest change first. 404 if the caller may not see it.",
        input_schema: space_schema, run: run_space,
    }
}
inventory::submit! { CommandSpace { command: "requirements.space", space: SpaceOf::Path } }
inventory::submit! { ShowsNoPersons { command: "requirements.space", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.store", method: Method::Post, path: "/api/spaces/{space_id}/requirements",
        status: 201,
        description: "Creates a requirement in a space with its first version: a title and numbered sections with \
            texts and images with markers (arrows, circles, rectangles). Needs requirements.write on the space's \
            team. 422 names every problem.",
        input_schema: store_schema, run: run_store,
    }
}
inventory::submit! { CommandSpace { command: "requirements.store", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.show", method: Method::Get, path: "/api/requirements/{requirement_id}",
        status: 200,
        description: "Shows a requirement: one version's title and sections (the newest unless version is given), \
            every version with what it added, changed or removed, the released version and the workflow state. \
            Approvals: approvals.show with artifact REQ-<id>.",
        input_schema: show_schema, run: run_show,
    }
}
inventory::submit! {
    CommandSpace { command: "requirements.show", space: SpaceOf::Object(requirement_space) }
}
inventory::submit! { ShowsNoPersons { command: "requirements.show", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.update", method: Method::Put, path: "/api/requirements/{requirement_id}",
        status: 200,
        description: "Saves the next version of a requirement (a stored version never changes) on top of \
            base_version: 409 if another version was saved since or nothing changed. A new version withdraws the \
            requirement's approvals; the released version stays until the workflow releases the new one. Needs \
            requirements.write on the space's team.",
        input_schema: update_schema, run: run_update,
    }
}
inventory::submit! {
    CommandSpace { command: "requirements.update", space: SpaceOf::Object(requirement_space) }
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "requirements": index(call.user.id, None).await? })) })
}

fn run_space(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "requirements": index(call.user.id, Some(call.id("space_id")?)).await? })) })
}

/// An empty title arrives as `null` (the framework turns empty strings
/// into `null`); the rules then name it.
#[derive(Debug, Deserialize)]
struct StoreInput {
    #[serde(default)]
    title: Option<String>,
    sections: Value,
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        to_json(
            create(
                call.user.id,
                call.id("space_id")?,
                input.title.as_deref().unwrap_or_default(),
                &input.sections,
            )
            .await?,
        )
    })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let version = match call.input.get("version") {
            None | Some(Value::Null) => None,
            Some(value) => Some(
                value
                    .as_u64()
                    .and_then(|number| i32::try_from(number).ok())
                    .ok_or_else(|| laravel::abort_with(404, "no such version"))?,
            ),
        };
        to_json(show(call.user.id, call.id("requirement_id")?, version).await?)
    })
}

#[derive(Debug, Deserialize)]
struct UpdateInput {
    base_version: i32,
    #[serde(default)]
    title: Option<String>,
    sections: Value,
}

fn run_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: UpdateInput = call.input()?;
        to_json(
            update(
                call.user.id,
                call.id("requirement_id")?,
                input.base_version,
                input.title.as_deref().unwrap_or_default(),
                &input.sections,
            )
            .await?,
        )
    })
}
