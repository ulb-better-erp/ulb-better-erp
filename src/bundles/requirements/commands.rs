//! The commands of the bundle `requirements`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`). The pages read with the
//! same functions (`page.rs`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_requirements::{
    MAX_HEADING_CHARS, MAX_IMAGES, MAX_INTAKE_NAME_CHARS, MAX_LABEL_CHARS, MAX_MARKERS, MAX_SECTIONS, MAX_TEXT_CHARS,
    MAX_TITLE_CHARS,
};

use super::intake::{open_intakes, space_of_intake, submit, update_intake};
use super::{KEY, create_classed, index, readable_space, show, update, visible};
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
        "properties": {
            "space_id": id_property(),
            "title": title_property(),
            "sections": sections_property(),
            "class": crate::references::classes::class_property(),
            "service": crate::references::classes::service_property(),
        },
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
pub(super) fn requirement_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let (_, space) = visible(call.user.id, call.id("requirement_id")?).await?;
        Ok(Some(space.id))
    })
}

/// The space of the requirement for whoever sees it or submitted it (#74).
pub(super) fn readable_requirement_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move { Ok(Some(readable_space(call.user.id, call.id("requirement_id")?).await?)) })
}

/// The space of the intake in the input; `404` for an unknown one.
fn intake_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move { Ok(Some(space_of_intake(call.id("intake_id")?).await?)) })
}

fn intake_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "name": { "type": "string", "minLength": 1, "maxLength": MAX_INTAKE_NAME_CHARS,
                      "description": "The name submitters see instead of the space's" },
            "open": { "type": "boolean", "description": "Whether the intake takes new submissions" },
        },
        "required": ["space_id", "name", "open"],
        "additionalProperties": false,
    })
}

fn submit_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "intake_id": id_property(), "title": title_property(), "sections": sections_property() },
        "required": ["intake_id", "title", "sections"],
        "additionalProperties": false,
    })
}

const NO_PERSONS: &str = "requirements name spaces, titles, sections and version numbers, never an account; \
    approvers are shown by approvals.show under its rules";

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.index", method: Method::Get, path: "/api/requirements", status: 200,
        description: "Lists the requirements (REQ-…) of every space the caller sees and the caller's own \
            submissions, newest change first (at most 200): title, space (for a submission to a space the caller \
            does not see: the intake's name), newest and released version.",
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
    CommandSpace { command: "requirements.show", space: SpaceOf::Object(readable_requirement_space) }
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

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.intakes.list", method: Method::Get, path: "/api/requirement-intakes",
        status: 200,
        description: "The open intakes every signed-in account may submit a requirement to: id and name, sorted by \
            name.",
        input_schema: all_schema, run: run_intakes,
    }
}
inventory::submit! { CommandSpace { command: "requirements.intakes.list", space: SpaceOf::Instance } }
inventory::submit! { ShowsNoPersons { command: "requirements.intakes.list", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.intake.update", method: Method::Put,
        path: "/api/spaces/{space_id}/requirements/intake", status: 200,
        description: "Names the space's intake and opens or closes it for submissions from accounts outside the \
            team (ANF-11). Needs spaces.manage on the space's team (403); 404 if the caller may not see the space.",
        input_schema: intake_schema, run: run_intake_update,
    }
}
inventory::submit! { CommandSpace { command: "requirements.intake.update", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "requirements.submit", method: Method::Post,
        path: "/api/requirement-intakes/{intake_id}/requirements", status: 201,
        description: "Submits a requirement through an open intake (requirements.intakes.list): a new requirement \
            with the caller's first version, in the workflow like any other. Every signed-in account may submit \
            and then reads its own submission; sections carry no images. 404 for a closed or unknown intake, 422 \
            names every problem.",
        input_schema: submit_schema, run: run_submit,
    }
}
inventory::submit! { CommandSpace { command: "requirements.submit", space: SpaceOf::Object(intake_space) } }

fn run_intakes(_call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "intakes": open_intakes().await? })) })
}

#[derive(Debug, Deserialize)]
struct IntakeInput {
    #[serde(default)]
    name: Option<String>,
    open: bool,
}

fn run_intake_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: IntakeInput = call.input()?;
        to_json(
            update_intake(
                call.user.id,
                call.id("space_id")?,
                input.name.as_deref().unwrap_or_default(),
                input.open,
            )
            .await?,
        )
    })
}

fn run_submit(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        to_json(
            submit(
                call.user.id,
                call.id("intake_id")?,
                input.title.as_deref().unwrap_or_default(),
                &input.sections,
            )
            .await?,
        )
    })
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
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    service: Option<String>,
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        to_json(
            create_classed(
                call.user.id,
                call.id("space_id")?,
                input.title.as_deref().unwrap_or_default(),
                &input.sections,
                &crate::references::classes::Asked {
                    class: input.class.as_deref(),
                    service: input.service.as_deref(),
                },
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
