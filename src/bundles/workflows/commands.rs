//! The commands of the bundle `workflows`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`), the same functions the
//! pages call.

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_workflows::{MAX_COMMENT_CHARS, MAX_LABEL_CHARS};

use super::documents::space_of;
use super::{KEY, Workflow, add_version, bind, bindings, create, document, index, show, transition};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn definition_property() -> Value {
    json!({
        "type": "object",
        "description": "The workflow: `states` (key, label, category todo|in_progress|done), `initial` (a state's key) \
            and `transitions` (key, label, from: state keys or empty for every state, to, conditions: \
            [{type: permission, key} | {type: assignee} | {type: hook, key}], validators: [{type: comment}], post_functions: \
            [{type: assign_to_actor} | {type: unassign} | {type: set_resolution, value} | {type: clear_resolution} | \
            {type: hook, key}]). Keys: a-z, 0-9, _ and ., starting with a letter.",
        "required": ["states", "initial", "transitions"],
    })
}

fn artifact_property() -> Value {
    json!({ "type": "string", "pattern": "^[A-Z]+-[0-9]+$", "description": "The artifact's ID, such as TK-3" })
}

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn show_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "workflow_id": id_property(), "version": id_property() },
        "required": ["workflow_id"],
        "additionalProperties": false,
    })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "pattern": "^[a-z][a-z0-9_.]{0,47}$" },
            "name": { "type": "string", "minLength": 1, "maxLength": MAX_LABEL_CHARS },
            "definition": definition_property(),
        },
        "required": ["key", "name", "definition"],
        "additionalProperties": false,
    })
}

fn version_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "workflow_id": id_property(), "definition": definition_property() },
        "required": ["workflow_id", "definition"],
        "additionalProperties": false,
    })
}

fn binding_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "artifact_type": { "type": "string", "pattern": "^[A-Z]+$", "description": "Prefix such as TK" },
            "workflow_id": { "type": ["integer", "null"], "minimum": 1, "description": "null: no workflow" },
        },
        "required": ["artifact_type", "workflow_id"],
        "additionalProperties": false,
    })
}

fn document_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "artifact": artifact_property() },
        "required": ["artifact"],
        "additionalProperties": false,
    })
}

fn transition_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "artifact": artifact_property(),
            "transition": { "type": "string", "description": "The transition's key" },
            "comment": { "type": "string", "maxLength": MAX_COMMENT_CHARS },
        },
        "required": ["artifact", "transition"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "workflows.index", method: Method::Get, path: "/api/workflows", status: 200,
        description: "Lists the workflows with their newest version and the artifact types bound to them, and every \
            artifact type with its workflow (`bindings`).",
        input_schema: no_input, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "workflows.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "workflows.index", reason: "workflows and bindings name no account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "workflows.show", method: Method::Get, path: "/api/workflows/{workflow_id}", status: 200,
        description: "Shows a workflow with the definition of its newest version, or of `version`, and the list of \
            its versions.",
        input_schema: show_schema, run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "workflows.show", space: SpaceOf::Object(no_space_of_workflow) } }
inventory::submit! {
    ShowsNoPersons { command: "workflows.show", reason: "a definition names permission keys, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "workflows.store", method: Method::Post, path: "/api/workflows", status: 201,
        description: "Creates a workflow (key, name) with its definition as version 1. Needs workflows.manage on \
            the root; 422 names every problem of the definition.",
        input_schema: store_schema, run: run_store,
    }
}
inventory::submit! { CommandSpace { command: "workflows.store", space: SpaceOf::Instance } }

inventory::submit! {
    Command {
        bundle: KEY, name: "workflows.versions.store", method: Method::Post,
        path: "/api/workflows/{workflow_id}/versions", status: 201,
        description: "Stores a changed definition as the next version of a workflow; documents already running \
            stay on their version. Needs workflows.manage on the root; 409 when it equals the newest version.",
        input_schema: version_schema, run: run_version,
    }
}
inventory::submit! {
    CommandSpace { command: "workflows.versions.store", space: SpaceOf::Object(no_space_of_workflow) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "workflows.bindings.update", method: Method::Put, path: "/api/workflow-bindings",
        status: 200,
        description: "Lets the documents of an artifact type (prefix such as TK) start on a workflow, or on none \
            (workflow_id null). Needs workflows.manage on the root.",
        input_schema: binding_schema, run: run_bind,
    }
}
inventory::submit! {
    CommandSpace { command: "workflows.bindings.update", space: SpaceOf::Object(no_space_of_binding) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "workflows.documents.show", method: Method::Get,
        path: "/api/workflow-documents/{artifact}", status: 200,
        description: "Shows the workflow state of an artifact (such as TK-3): its state, the transitions the caller \
            may start, assignee, resolution and history. 404 if the caller may not see the artifact or its type \
            runs on no workflow.",
        input_schema: document_schema, run: run_document,
    }
}
inventory::submit! {
    CommandSpace { command: "workflows.documents.show", space: SpaceOf::Object(space_of_artifact) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "workflows.documents.transition", method: Method::Post,
        path: "/api/workflow-documents/{artifact}/transitions", status: 200,
        description: "Runs a transition (its key) on an artifact, with an optional comment. The server checks the \
            state, the conditions (403) and the validators (422); 409 when the document changed meanwhile.",
        input_schema: transition_schema, run: run_transition,
    }
}
inventory::submit! {
    CommandSpace { command: "workflows.documents.transition", space: SpaceOf::Object(space_of_artifact) }
}

/// Workflows belong to no space: `404` for an unknown one, else no space.
pub(super) fn no_space_of_workflow(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        Workflow::find(call.id("workflow_id")?)
            .await?
            .ok_or_else(|| laravel::abort(404))?;
        Ok(None)
    })
}

/// A binding belongs to no space; the workflow it names is checked by the
/// command (`422`).
fn no_space_of_binding(_call: &Call) -> SpaceFuture<'_> {
    Box::pin(async { Ok(None) })
}

/// The space of the artifact; `404` for one the caller does not see.
pub(super) fn space_of_artifact(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let artifact = call.input.get("artifact").and_then(Value::as_str).unwrap_or_default();
        space_of(call.user.id, artifact).await
    })
}

fn run_index(_call: Call) -> CommandFuture {
    Box::pin(
        async move { Ok(json!({ "workflows": to_json(index().await?)?, "bindings": to_json(bindings().await?)? })) },
    )
}

#[derive(Debug, Deserialize)]
struct ShowInput {
    version: Option<u64>,
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ShowInput = call.input()?;
        to_json(show(call.id("workflow_id")?, input.version).await?)
    })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    key: String,
    name: String,
    definition: Value,
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        to_json(create(call.user.id, &input.key, &input.name, &input.definition).await?)
    })
}

#[derive(Debug, Deserialize)]
struct VersionInput {
    definition: Value,
}

fn run_version(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: VersionInput = call.input()?;
        to_json(add_version(call.user.id, call.id("workflow_id")?, &input.definition).await?)
    })
}

#[derive(Debug, Deserialize)]
struct BindInput {
    artifact_type: String,
    workflow_id: Option<u64>,
}

fn run_bind(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: BindInput = call.input()?;
        to_json(bind(call.user.id, &input.artifact_type, input.workflow_id).await?)
    })
}

#[derive(Debug, Deserialize)]
struct DocumentInput {
    artifact: String,
}

fn run_document(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: DocumentInput = call.input()?;
        to_json(document(call.user.id, &input.artifact).await?)
    })
}

#[derive(Debug, Deserialize)]
struct TransitionInput {
    artifact: String,
    transition: String,
    comment: Option<String>,
}

fn run_transition(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: TransitionInput = call.input()?;
        to_json(transition(call.user.id, &input.artifact, &input.transition, input.comment).await?)
    })
}
