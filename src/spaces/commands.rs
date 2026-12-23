//! The spaces' commands: one implementation each for REST and MCP
//! (`okf/architecture/registry.md`). Reading follows `OrgTree::can_see` on
//! the team (else `404`); every change needs a manager of the team or
//! above (else `403`) and runs under the spaces write lock.

use laravel::model::{create, update};
use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_core::InformationClass;
use ulb_core::registry::CORE;
use ulb_core::space as rules;

use super::{
    Space, SpaceSection, class_of, create_space, detail, locked, rejected, require_manager, require_visible, summary,
    teams_of, visible_spaces,
};
use crate::registry::{Call, Command, CommandFuture, Method};

const CLASSES: [&str; 4] = ["V1", "V2", "V3", "V4"];

/// A name of a space or section.
fn name_property() -> Value {
    json!({ "type": "string", "minLength": 1, "maxLength": rules::MAX_NAME_CHARS })
}

/// An id, as path parameters and references carry it.
fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn empty_schema() -> Value {
    json!({ "type": "object", "additionalProperties": false })
}

fn space_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space_id": id_property() },
        "required": ["space_id"],
        "additionalProperties": false,
    })
}

fn new_space_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "team_id": { "type": "integer", "minimum": 1, "description": "The owning team (a unit whose level owns services)" },
            "name": name_property(),
            "class": { "type": "string", "enum": CLASSES, "description": "Information class, default V2" },
        },
        "required": ["team_id", "name"],
        "additionalProperties": false,
    })
}

fn edit_space_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "name": name_property(),
            "class": { "type": "string", "enum": CLASSES, "description": "Only raised, never lowered" },
        },
        "required": ["space_id"],
        "additionalProperties": false,
    })
}

fn new_section_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "name": name_property(),
        },
        "required": ["space_id", "name"],
        "additionalProperties": false,
    })
}

fn section_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "section_id": id_property(),
        },
        "required": ["space_id", "section_id"],
        "additionalProperties": false,
    })
}

fn edit_section_schema() -> Value {
    let mut schema = section_schema();
    schema["properties"]["name"] = name_property();
    schema["required"] = json!(["space_id", "section_id", "name"]);
    schema
}

inventory::submit! {
    Command {
        bundle: CORE, name: "spaces.index", method: Method::Get, path: "/api/spaces", status: 200,
        description: "Lists the spaces the caller sees, sorted by name, each with its team and information class.",
        input_schema: empty_schema, run: index,
    }
}
inventory::submit! {
    Command {
        bundle: CORE, name: "spaces.show", method: Method::Get, path: "/api/spaces/{space_id}", status: 200,
        description: "Shows a space with its sections (the team's services) and the slots (board, items, desk, wiki, files, chat) \
            whose bundles are switched on. 404 if the caller may not see it.",
        input_schema: space_schema, run: show,
    }
}
inventory::submit! {
    Command {
        bundle: CORE, name: "spaces.store", method: Method::Post, path: "/api/spaces", status: 201,
        description: "Creates the space of a team. Needs a manager of the team or above; one space per team; \
            class V1 or V2 in zone N, V3 only in zone V3, never V4.",
        input_schema: new_space_schema, run: store,
    }
}
inventory::submit! {
    Command {
        bundle: CORE, name: "spaces.update", method: Method::Patch, path: "/api/spaces/{space_id}", status: 200,
        description: "Renames a space or raises its information class. Needs a manager of the team or above; \
            a class is never lowered.",
        input_schema: edit_space_schema, run: update_space,
    }
}
inventory::submit! {
    Command {
        bundle: CORE, name: "spaces.sections.store", method: Method::Post, path: "/api/spaces/{space_id}/sections",
        status: 201,
        description: "Adds a section (one of the team's services) to a space. Needs a manager of the team or above; \
            names are unique in the space.",
        input_schema: new_section_schema, run: section_store,
    }
}
inventory::submit! {
    Command {
        bundle: CORE, name: "spaces.sections.update", method: Method::Patch,
        path: "/api/spaces/{space_id}/sections/{section_id}", status: 200,
        description: "Renames a section of a space. Needs a manager of the team or above.",
        input_schema: edit_section_schema, run: section_update,
    }
}
inventory::submit! {
    Command {
        bundle: CORE, name: "spaces.sections.destroy", method: Method::Delete,
        path: "/api/spaces/{space_id}/sections/{section_id}", status: 200,
        description: "Removes a section from a space. Needs a manager of the team or above.",
        input_schema: section_schema, run: section_destroy,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpaceRef {
    space_id: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewSpace {
    team_id: u64,
    name: String,
    class: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditSpace {
    space_id: u64,
    name: Option<String>,
    class: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewSection {
    space_id: u64,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SectionRef {
    space_id: u64,
    section_id: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct EditSection {
    space_id: u64,
    section_id: u64,
    name: String,
}

fn parse_class(text: &str) -> laravel::Result<InformationClass> {
    text.parse()
        .map_err(|error: ulb_core::UnknownClass| laravel::abort_with(422, error.to_string()))
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let spaces = visible_spaces(call.user.id).await?;
        let teams = teams_of(spaces.iter().map(|space| space.team_id).collect()).await?;
        Ok(json!(
            spaces.iter().map(|space| summary(space, &teams)).collect::<Vec<_>>()
        ))
    })
}

fn show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let SpaceRef { space_id } = call.input()?;
        let space = require_visible(call.user.id, space_id).await?;
        detail(&space).await
    })
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: NewSpace = call.input()?;
        let class = parse_class(input.class.as_deref().unwrap_or("V2"))?;
        // Unknown or hidden team: 404 for everyone, managers or not.
        crate::org::require_unit(call.user.id, input.team_id).await?;
        require_manager(call.user.id, input.team_id).await?;
        let space = create_space(input.team_id, &input.name, class).await?;
        detail(&space).await
    })
}

fn update_space(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: EditSpace = call.input()?;
        let space = require_visible(call.user.id, input.space_id).await?;
        require_manager(call.user.id, space.team_id).await?;
        let class = input.class.as_deref().map(parse_class).transpose()?;
        let space = locked(async || {
            let mut space = Space::find(space.id).await?.or_abort(404)?;
            let name = match &input.name {
                Some(name) => rules::check_name(name).map_err(|error| rejected(&error))?,
                None => space.name.clone(),
            };
            let class = class.unwrap_or_else(|| class_of(&space));
            rules::check_class(Some(class_of(&space)), class, crate::zones::ZONE).map_err(|error| rejected(&error))?;
            // A V3 space has no wiki pages: they live in GitLab, cleared up
            // to V2 (CLS-02.3).
            if crate::references::classes::needs_clearance(class) {
                let id = space.id;
                let pages: Option<bool> =
                    laravel::db::query!("SELECT EXISTS (SELECT 1 FROM wiki_pages WHERE space_id = {id})")
                        .scalar()
                        .await?;
                if pages.unwrap_or(false) {
                    return Err(laravel::abort_with(
                        422,
                        "class: a V3 space has no wiki pages (they live in GitLab, cleared up to V2); move them first",
                    ));
                }
            }
            let raised = class > class_of(&space);
            update!(space {
                name: name,
                class: class.label()
            })
            .await?;
            if raised {
                crate::references::classes::raise_space(space.id, class).await?;
            }
            Ok(space)
        })
        .await?;
        detail(&space).await
    })
}

/// The section `section_id` of a space the caller manages, under the lock.
async fn managed_section(call: &Call, space_id: u64, section_id: u64) -> laravel::Result<SpaceSection> {
    let space = require_visible(call.user.id, space_id).await?;
    require_manager(call.user.id, space.team_id).await?;
    SpaceSection::query()
        .filter(SpaceSection::id.eq(section_id) & SpaceSection::space_id.eq(space.id))
        .first()
        .await?
        .or_abort(404)
}

/// The names of the other sections of a space.
async fn other_names(space_id: u64, except: Option<u64>) -> laravel::Result<Vec<String>> {
    Ok(SpaceSection::query()
        .filter(SpaceSection::space_id.eq(space_id))
        .get()
        .await?
        .into_iter()
        .filter(|section| Some(section.id) != except)
        .map(|section| section.name)
        .collect())
}

fn section_json(section: &SpaceSection) -> Value {
    json!({ "id": section.id, "space_id": section.space_id, "name": section.name })
}

fn section_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: NewSection = call.input()?;
        let space = require_visible(call.user.id, input.space_id).await?;
        require_manager(call.user.id, space.team_id).await?;
        let section = locked(async || {
            let name = rules::check_section_name(&input.name, &other_names(space.id, None).await?)
                .map_err(|error| rejected(&error))?;
            create!(SpaceSection {
                space_id: space.id,
                name: name
            })
            .await
        })
        .await?;
        Ok(section_json(&section))
    })
}

fn section_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: EditSection = call.input()?;
        let section = locked(async || {
            let mut section = managed_section(&call, input.space_id, input.section_id).await?;
            let name = rules::check_section_name(&input.name, &other_names(section.space_id, Some(section.id)).await?)
                .map_err(|error| rejected(&error))?;
            update!(section { name: name }).await?;
            Ok(section)
        })
        .await?;
        Ok(section_json(&section))
    })
}

fn section_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: SectionRef = call.input()?;
        locked(async || {
            let section = managed_section(&call, input.space_id, input.section_id).await?;
            section.delete().await
        })
        .await?;
        Ok(json!({ "deleted": input.section_id }))
    })
}
