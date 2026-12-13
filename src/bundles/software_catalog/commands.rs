//! The commands of the bundle `software-catalog`: one implementation each
//! for REST and MCP (`okf/architecture/registry.md`).

use serde_json::{Map, Value, json};
use ulb_bundle_software_catalog::view::{Filter, MAX_QUERY};

use super::{KEY, detail, listing};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn text_property(description: &str) -> Value {
    json!({ "type": "string", "maxLength": 255, "description": description })
}

fn index_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": text_property("component, api, resource, system, domain or another kind"),
            "owner": text_property("Owner as a full reference, such as group:default/katalogdienste"),
            "part_of": text_property("System or domain as a full reference"),
            "lifecycle": text_property("Such as production or experimental"),
            "type": text_property("spec.type, such as service or website"),
            "q": { "type": "string", "maxLength": MAX_QUERY, "description": "Words in name, title, description or tags" },
        },
        "additionalProperties": false,
    })
}

fn show_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": text_property("Kind of the entity, such as component"),
            "namespace": text_property("Namespace, usually default"),
            "name": text_property("Name of the entity"),
        },
        "required": ["kind", "namespace", "name"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "software_catalog.index", method: Method::Get, path: "/api/catalog", status: 200,
        description: "Lists the software catalog (Backstage entities: components, APIs, resources, systems, \
            domains) with title, type, lifecycle, owner and system; filter by kind, owner, part_of, lifecycle, type \
            and words (q). Also returns the values each filter offers.",
        input_schema: index_schema, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "software_catalog.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons {
        command: "software_catalog.index",
        reason: "entities name teams and Backstage references from repositories, never a platform account",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "software_catalog.show", method: Method::Get,
        path: "/api/catalog/{kind}/{namespace}/{name}", status: 200,
        description: "Shows one catalog entity: its fields, links, annotations, its relations from both ends \
            (ownedBy, partOf, dependsOn, providesApi, consumesApi and their reverses; a target the catalog does \
            not hold has no title) and its catalog-info.yaml. 404 if the catalog does not hold it.",
        input_schema: show_schema, run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "software_catalog.show", space: SpaceOf::Object(no_space_of_entity) } }
inventory::submit! {
    ShowsNoPersons {
        command: "software_catalog.show",
        reason: "an entity names teams and Backstage references from repositories, never a platform account",
    }
}

/// The text in `name`: a path or query value of digits arrives as a number
/// (`ulb_core::registry::rest_input`), so a name such as `2024` is text too.
pub(super) fn text_of(input: &Map<String, Value>, name: &str) -> Option<String> {
    match input.get(name)? {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
    .filter(|text| !text.trim().is_empty())
}

/// The list filter of `input` (REST query or MCP arguments, page query).
pub(super) fn filter_of(input: &Map<String, Value>) -> Filter {
    Filter {
        kind: text_of(input, "kind"),
        owner: text_of(input, "owner"),
        part_of: text_of(input, "part_of"),
        lifecycle: text_of(input, "lifecycle"),
        entity_type: text_of(input, "type"),
        text: text_of(input, "q").map(|text| text.chars().take(MAX_QUERY).collect()),
    }
}

/// Catalog entities lie in no space; an unknown reference answers `404`
/// before the switch check, so a switched-off catalog does not tell which
/// entities exist.
pub(super) fn no_space_of_entity(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
        detail(&part("kind")?, &part("namespace")?, &part("name")?).await?;
        Ok(None)
    })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(listing(&filter_of(&call.input)).await?) })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
        to_json(detail(&part("kind")?, &part("namespace")?, &part("name")?).await?)
    })
}
