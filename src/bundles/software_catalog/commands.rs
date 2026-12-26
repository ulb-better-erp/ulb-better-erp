//! The commands of the bundle `software-catalog`: one implementation each
//! for REST and MCP (`okf/architecture/registry.md`).

use serde_json::{Map, Value, json};
use ulb_bundle_software_catalog::meta::Governs;
use ulb_bundle_software_catalog::view::{Filter, MAX_QUERY};

use std::collections::BTreeSet;

use super::{KEY, change, decide_class_request, detail, find, listing, listing_without, update_meta};
use crate::outbox::connections::answers::{
    Asked, CorrectedFuture, ServiceAnswer, ServiceCorrection, ServiceList, array_at, entity_in,
};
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
    ServiceList {
        command: "software_catalog.index",
        group: Governs::Data,
        entries: |answer| array_at(answer, "entities"),
        services: |entry| entry.get("ref").and_then(Value::as_str).map(|reference| vec![reference.to_owned()]),
        after: list_without_held,
    }
}

/// Over MCP the list is made again from the catalog without the held
/// services (#835), not patched: its total, its facets and its sources
/// would name them otherwise (see [`listing_without`]).
fn list_without_held(_answer: Value, asked: Asked, held: BTreeSet<String>) -> CorrectedFuture {
    Box::pin(async move { to_json(listing_without(asked.user_id, &filter_of(&asked.input), &held).await?) })
}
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
// The answer is the data of the one service the path names: a pipeline
// source on this path names that service (#604).
inventory::submit! {
    crate::registry::SourceOf { command: "software_catalog.show", carries: crate::registry::Carries::Service }
}
inventory::submit! {
    ServiceCorrection { command: "software_catalog.show", after: show_without_held }
}

/// Over MCP the page of a service that stays names no held service (#835):
/// not as its system or owner, not in a relation, not as a conflict of its
/// source.
fn show_without_held(mut answer: Value, _asked: Asked, held: BTreeSet<String>) -> CorrectedFuture {
    Box::pin(async move {
        unname_shown(&mut answer, &held);
        Ok(answer)
    })
}

/// Takes the held services out of the page. The page's `yaml` is the
/// entity's file as written, which cannot be corrected line by line (a
/// service is written in many ways), so it fails closed: it is `null`
/// whenever the page named a held service before the correction.
fn unname_shown(answer: &mut Value, held: &BTreeSet<String>) {
    let names = |value: &Value| value.as_str().is_some_and(|reference| held.contains(reference));
    let mut named = false;
    for field in ["part_of", "owner"] {
        if answer.get(field).is_some_and(names) {
            answer[field] = Value::Null;
            named = true;
        }
    }
    if let Some(relations) = answer.get_mut("relations").and_then(Value::as_array_mut) {
        let before = relations.len();
        relations.retain(|relation| !relation.get("target").is_some_and(names));
        named |= relations.len() < before;
    }
    if let Some(conflicts) = answer.pointer_mut("/origin/conflicts").and_then(Value::as_array_mut) {
        let before = conflicts.len();
        conflicts.retain(|reference| !names(reference));
        named |= conflicts.len() < before;
    }
    if named && answer.get("yaml").is_some() {
        answer["yaml"] = Value::Null;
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
        find(&part("kind")?, &part("namespace")?, &part("name")?).await?;
        Ok(None)
    })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(listing(call.user.id, &filter_of(&call.input)).await?) })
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
inventory::submit! {
    // The edit answers the page, as `show` does.
    ServiceCorrection { command: "software_catalog.meta.update", after: show_without_held }
}

fn entity_schema() -> Value {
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
        bundle: KEY, name: "software_catalog.meta.approve", method: Method::Post,
        path: "/api/catalog/{kind}/{namespace}/{name}/meta/approve", status: 200,
        description: "Approves the change of the extra information that waits for a second person because it \
            moves a confidentiality class from or to V3 (CLS-01.7); it applies then. Needs \
            software_catalog.manage on the owning team; who asked for it cannot approve it. Returns the entity \
            as software_catalog.show does.",
        input_schema: entity_schema, run: run_meta_approve,
    }
}
inventory::submit! {
    CommandSpace { command: "software_catalog.meta.approve", space: SpaceOf::Object(no_space_of_entity) }
}
inventory::submit! {
    ServiceAnswer { command: "software_catalog.meta.approve", service: entity_in, group: Governs::Data }
}
inventory::submit! {
    // Answers the page, as `show` does.
    ServiceCorrection { command: "software_catalog.meta.approve", after: show_without_held }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "software_catalog.meta.withdraw", method: Method::Delete,
        path: "/api/catalog/{kind}/{namespace}/{name}/meta/request", status: 200,
        description: "Withdraws or rejects the change of the extra information that waits for a second person \
            (CLS-01.7); nothing changes. Needs software_catalog.manage on the owning team. Returns the entity as \
            software_catalog.show does.",
        input_schema: entity_schema, run: run_meta_withdraw,
    }
}
inventory::submit! {
    CommandSpace { command: "software_catalog.meta.withdraw", space: SpaceOf::Object(no_space_of_entity) }
}
inventory::submit! {
    ServiceAnswer { command: "software_catalog.meta.withdraw", service: entity_in, group: Governs::Data }
}
inventory::submit! {
    // Answers the page, as `show` does.
    ServiceCorrection { command: "software_catalog.meta.withdraw", after: show_without_held }
}

fn run_meta_approve(call: Call) -> CommandFuture {
    Box::pin(async move { run_decision(&call, true).await })
}

fn run_meta_withdraw(call: Call) -> CommandFuture {
    Box::pin(async move { run_decision(&call, false).await })
}

async fn run_decision(call: &Call, approve: bool) -> laravel::Result<Value> {
    let part = |name: &str| text_of(&call.input, name).ok_or_else(|| laravel::abort(404));
    to_json(
        decide_class_request(
            call.user.id,
            &part("kind")?,
            &part("namespace")?,
            &part("name")?,
            approve,
        )
        .await?,
    )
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The page loses the held system as `part_of`, `owner`, relation target
    /// and conflict of its source, and keeps everything else.
    #[test]
    fn a_shown_page_names_no_held_service() {
        let held = BTreeSet::from(["system:default/geheim".to_owned()]);
        let mut answer = json!({
            "part_of": "system:default/geheim",
            "owner": "system:default/geheim",
            "relations": [
                { "relation": "partOf", "target": "system:default/geheim", "title": "G" },
                { "relation": "ownedBy", "target": "group:default/team", "title": "T" },
                { "relation": "dependsOn" },
            ],
            "origin": { "conflicts": ["system:default/geheim", "system:default/offen"] },
        });
        unname_shown(&mut answer, &held);
        assert_eq!(
            answer,
            json!({
                "part_of": null,
                "owner": null,
                "relations": [
                    { "relation": "ownedBy", "target": "group:default/team", "title": "T" },
                    { "relation": "dependsOn" },
                ],
                "origin": { "conflicts": ["system:default/offen"] },
            })
        );
        let mut kept = json!({ "part_of": "system:default/offen", "owner": null, "origin": null });
        let before = kept.clone();
        unname_shown(&mut kept, &held);
        assert_eq!(kept, before);
        let mut bare = json!({});
        unname_shown(&mut bare, &held);
        assert_eq!(bare, json!({}));
    }

    /// The file of a page is `null` once the page named a held service, by
    /// whichever field; a page that names none keeps it, and a page without
    /// a file gets none.
    #[test]
    fn the_yaml_of_a_page_is_null_when_it_named_a_held_service() {
        let held = BTreeSet::from(["system:default/geheim".to_owned()]);
        let yaml = "spec:\n  system: GEHEIM\n";
        for named in [
            json!({ "part_of": "system:default/geheim" }),
            json!({ "owner": "system:default/geheim" }),
            json!({ "relations": [{ "target": "system:default/geheim" }] }),
            json!({ "origin": { "conflicts": ["system:default/geheim"] } }),
        ] {
            let mut page = named.clone();
            page["yaml"] = json!(yaml);
            unname_shown(&mut page, &held);
            assert_eq!(page["yaml"], Value::Null, "{named}");
        }
        let mut open = json!({
            "part_of": "system:default/offen",
            "relations": [{ "target": "group:default/team" }],
            "origin": { "conflicts": ["system:default/offen"] },
            "yaml": yaml,
        });
        unname_shown(&mut open, &held);
        assert_eq!(open["yaml"], yaml);
        let mut bare = json!({ "part_of": "system:default/geheim" });
        unname_shown(&mut bare, &held);
        assert_eq!(bare, json!({ "part_of": null }), "no file is added");
    }
}
