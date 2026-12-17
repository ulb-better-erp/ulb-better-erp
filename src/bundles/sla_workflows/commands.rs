//! The commands of the bundle `sla-workflows`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`).

use serde_json::{Value, json};

use super::{KEY, SlaCategory, delete, index, store, update};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn category_property() -> Value {
    json!({ "type": "integer", "minimum": 1, "description": "The category's id" })
}

fn fields() -> serde_json::Map<String, Value> {
    let value = json!({
        "name": { "type": "string", "minLength": 1, "maxLength": 80, "description": "Such as VPN-Zugang für Gast" },
        "workflow_id": {
            "type": ["integer", "null"],
            "minimum": 1,
            "description": "The workflow its tickets run on; null for the one bound to tickets",
        },
        "sla": {
            "type": "object",
            "description": "resolve_minutes (1 to 129600) and clock: {\"kind\": \"always\"} or {\"kind\": \
                \"service_hours\", \"days\": [1..7, Monday = 1], \"from\": minutes after midnight, \"to\": minutes \
                after midnight, \"holidays\": [\"YYYY-MM-DD\"]}, in the time zone Europe/Berlin",
        },
    });
    value.as_object().cloned().unwrap_or_default()
}

fn store_schema() -> Value {
    json!({ "type": "object", "properties": fields(), "required": ["name", "sla"], "additionalProperties": false })
}

fn update_schema() -> Value {
    let mut properties = fields();
    properties.insert("category".to_owned(), category_property());
    json!({
        "type": "object",
        "properties": properties,
        "required": ["category", "name", "sla"],
        "additionalProperties": false,
    })
}

fn category_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "category": category_property() },
        "required": ["category"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "sla_workflows.categories.index", method: Method::Get, path: "/api/sla-categories",
        status: 200,
        description: "The central catalog of request categories: name, the workflow their tickets run on (null: \
            the one bound to tickets) and the SLA with its text, such as \"8 Stunden in den Servicezeiten ...\".",
        input_schema: no_input, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "sla_workflows.categories.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "sla_workflows.categories.index", reason: "categories, workflows and times, no account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "sla_workflows.categories.store", method: Method::Post, path: "/api/sla-categories",
        status: 201,
        description: "Adds a category to the central catalog. Needs sla_workflows.manage on the root unit; 409 for \
            a name taken.",
        input_schema: store_schema, run: run_store,
    }
}
inventory::submit! {
    CommandSpace { command: "sla_workflows.categories.store", space: SpaceOf::Object(no_space_of_workflow) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "sla_workflows.categories.update", method: Method::Put,
        path: "/api/sla-categories/{category}", status: 200,
        description: "Changes a category: name, workflow and SLA, all sent. Tickets keep their deadline until \
            their category is set again. Needs sla_workflows.manage on the root unit.",
        input_schema: update_schema, run: run_update,
    }
}
inventory::submit! {
    CommandSpace { command: "sla_workflows.categories.update", space: SpaceOf::Object(no_space_of_category) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "sla_workflows.categories.destroy", method: Method::Delete,
        path: "/api/sla-categories/{category}", status: 200,
        description: "Removes a category; its tickets keep their deadline and lose the category. Needs \
            sla_workflows.manage on the root unit.",
        input_schema: category_schema, run: run_delete,
    }
}
inventory::submit! {
    CommandSpace { command: "sla_workflows.categories.destroy", space: SpaceOf::Object(no_space_of_category) }
}

/// Workflows and categories lie in no space; an unknown workflow is the
/// command's `422`.
fn no_space_of_workflow(_call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move { Ok(None) })
}

/// Categories lie in no space; an unknown one answers `404`.
fn no_space_of_category(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        SlaCategory::find(call.id("category")?)
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        Ok(None)
    })
}

/// The category's fields of the input, without its id.
fn body(call: &Call) -> Value {
    let mut input = call.input.clone();
    input.remove("category");
    Value::Object(input)
}

fn run_index(_call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "categories": to_json(index().await?)? })) })
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(store(call.user.id, &body(&call)).await?) })
}

fn run_update(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(update(call.user.id, call.id("category")?, &body(&call)).await?) })
}

fn run_delete(call: Call) -> CommandFuture {
    Box::pin(async move {
        let id = call.id("category")?;
        delete(call.user.id, id).await?;
        Ok(json!({ "deleted": id }))
    })
}
