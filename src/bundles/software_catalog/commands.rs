//! The commands of the bundle `software-catalog`: one implementation each
//! for REST and MCP (`okf/architecture/registry.md`).

use serde_json::{Map, Value, json};
use ulb_bundle_software_catalog::meta::Governs;
use ulb_bundle_software_catalog::view::{Filter, MAX_QUERY};

use super::{KEY, change, detail, find, listing, update_meta};
use crate::outbox::connections::answers::{ServiceAnswer, entity_in};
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
    ServiceAnswer { command: "software_catalog.show", service: entity_in, group: Governs::Data }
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
        find(&part("kind")?, &part("namespace")?, &part("name")?).await?;
        Ok(None)
    })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(listing(&filter_of(&call.input)).await?) })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
        to_json(detail(call.user.id, &part("kind")?, &part("namespace")?, &part("name")?).await?)
    })
}

fn meta_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": text_property("Kind of the entity, such as component"),
            "namespace": text_property("Namespace, usually default"),
            "name": text_property("Name of the entity"),
            "values": {
                "type": "object",
                "description": "The values of the fields of the definition catalog-entity-meta (software_catalog.show \
                    returns it under meta.definition): confidentiality_data, confidentiality_code, confidentiality_kpi and confidentiality_docs (confidentiality classes V1 to V3 of the service's data, software code, KPIs and documentation; without confidentiality_kpi the KPIs take the data class), owning_unit (an organisation unit \
                    id), stakeholders as a list of {person: account id or unit: unit id, role}. Replaces all values; \
                    an empty value removes a field.",
            },
        },
        "required": ["kind", "namespace", "name", "values"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "software_catalog.meta.update", method: Method::Put,
        path: "/api/catalog/{kind}/{namespace}/{name}/meta", status: 200,
        description: "Replaces the extra information of a catalog entity: the confidentiality classes of its data, \
            software code, KPIs and documentation (V1 to V3 each; V4 is refused), owning team, stakeholders and the other fields of the definition. Needs \
            software_catalog.manage on the owning team (and on a new one). Returns the entity as \
            software_catalog.show does.",
        input_schema: meta_schema, run: run_meta_update,
    }
}
inventory::submit! {
    CommandSpace { command: "software_catalog.meta.update", space: SpaceOf::Object(no_space_of_entity) }
}
inventory::submit! {
    ServiceAnswer { command: "software_catalog.meta.update", service: entity_in, group: Governs::Data }
}

fn run_meta_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
        let values = call
            .input
            .get("values")
            .and_then(Value::as_object)
            .ok_or_else(|| laravel::abort_with(422, "values: is a map of field values"))?;
        let shown = update_meta(
            call.user.id,
            &part("kind")?,
            &part("namespace")?,
            &part("name")?,
            values,
        )
        .await?;
        to_json(shown)
    })
}

fn change_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": text_property("Kind of the entity, such as component"),
            "namespace": text_property("Namespace, usually default"),
            "name": text_property("Name of the entity"),
            "fields": {
                "type": "object",
                "description": "The fields to change by path, such as metadata.title, spec.owner or spec.dependsOn \
                    (the page lists a kind's fields; texts are strings, tags and references lists of strings, links a \
                    list of {url, title}). An empty value removes a field; a field not given stays.",
            },
        },
        "required": ["kind", "namespace", "name", "fields"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "software_catalog.change", method: Method::Post,
        path: "/api/catalog/{kind}/{namespace}/{name}/changes", status: 202,
        description: "Asks for a change of a catalog entity read from a GitLab project: the platform opens a merge \
            request with the edited catalog-info.yaml in that project (never merged by the platform). Needs \
            software_catalog.manage on the owning team; at most 20 changes per hour. Returns the change and its \
            state (pending until GitLab has the merge request).",
        input_schema: change_schema, run: run_change,
    }
}
inventory::submit! {
    CommandSpace { command: "software_catalog.change", space: SpaceOf::Object(no_space_of_entity) }
}
inventory::submit! {
    ServiceAnswer { command: "software_catalog.change", service: entity_in, group: Governs::Data }
}

fn run_change(call: Call) -> CommandFuture {
    Box::pin(async move {
        let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
        let fields = call
            .input
            .get("fields")
            .and_then(Value::as_object)
            .ok_or_else(|| laravel::abort_with(422, "fields: is a map of field paths to values"))?;
        let (entity, _) = find(&part("kind")?, &part("namespace")?, &part("name")?).await?;
        to_json(change::request(call.user.id, &entity, fields).await?)
    })
}

fn docs_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "kind": text_property("Kind of the entity, such as component"),
            "namespace": text_property("Namespace, usually default"),
            "name": text_property("Name of the entity"),
            "page": text_property("Page of the docs folder, such as guide/install.md; default index.md"),
        },
        "required": ["kind", "namespace", "name"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "software_catalog.docs", method: Method::Get,
        path: "/api/catalog/{kind}/{namespace}/{name}/docs", status: 200,
        description: "The TechDocs of a catalog entity, read from its GitLab project (annotation \
            backstage.io/techdocs-ref: dir:<folder> with mkdocs.yml): site name, navigation and one page as a tree \
            of allowed elements (no HTML). A prebuilt site (url:) is returned as a link.",
        input_schema: docs_schema, run: run_docs,
    }
}
inventory::submit! {
    CommandSpace { command: "software_catalog.docs", space: SpaceOf::Object(no_space_of_entity) }
}
inventory::submit! {
    ServiceAnswer { command: "software_catalog.docs", service: entity_in, group: Governs::Data }
}
inventory::submit! {
    ShowsNoPersons {
        command: "software_catalog.docs",
        reason: "Docs pages from a repository; the platform adds no account to them.",
    }
}

fn run_docs(call: Call) -> CommandFuture {
    Box::pin(async move {
        let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
        let (entity, _) = find(&part("kind")?, &part("namespace")?, &part("name")?).await?;
        let page = text_of(&call.input, "page");
        to_json(super::docs::docs(&entity, page.as_deref()).await?)
    })
}
