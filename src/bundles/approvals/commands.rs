//! The commands of the bundle `approvals`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::rules::space_of_rule;
use super::{KEY, approve, create, delete, index, status};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn artifact_property() -> Value {
    json!({ "type": "string", "pattern": "^[A-Z]+-[0-9]+$", "description": "The artifact's ID, such as TK-3" })
}

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "role_id": id_property(),
            "artifact_type": {
                "type": ["string", "null"], "pattern": "^[A-Z]{1,16}$",
                "description": "Prefix such as TK; null or left out for every type"
            },
            "space": {
                "type": ["integer", "null"], "minimum": 1,
                "description": "The space's id; null or left out for every space"
            },
        },
        "required": ["role_id"],
        "additionalProperties": false,
    })
}

fn rule_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "rule_id": id_property() },
        "required": ["rule_id"],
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

inventory::submit! {
    Command {
        bundle: KEY, name: "approvals.rules.index", method: Method::Get, path: "/api/approval-rules", status: 200,
        description: "Lists the approval rules: which role approves documents of which artifact type and/or in \
            which space. Only rules of spaces and roles the caller sees.",
        input_schema: no_input, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "approvals.rules.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "approvals.rules.index", reason: "a rule names a role, a type and a space, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "approvals.rules.store", method: Method::Post, path: "/api/approval-rules", status: 201,
        description: "Adds an approval rule: holders of role_id approve documents of artifact_type, in space (its \
            id), or both (one of them is needed). Needs approvals.manage on the space's team, or on the root for a \
            rule of every space; 409 when the rule exists.",
        input_schema: store_schema, run: run_store,
    }
}
inventory::submit! { CommandSpace { command: "approvals.rules.store", space: SpaceOf::Object(space_of_input) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "approvals.rules.destroy", method: Method::Delete, path: "/api/approval-rules/{rule_id}",
        status: 200,
        description: "Removes an approval rule and its approvals. Needs approvals.manage where the rule takes \
            effect.",
        input_schema: rule_schema, run: run_destroy,
    }
}
inventory::submit! { CommandSpace { command: "approvals.rules.destroy", space: SpaceOf::Object(space_of_rule_call) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "approvals.show", method: Method::Get, path: "/api/approvals/{artifact}", status: 200,
        description: "Shows the approvals of an artifact (such as TK-3): the rules that apply, which have an \
            approval and by whom, whether it is approved and whether the caller may approve now. 404 if the \
            caller may not see the artifact.",
        input_schema: document_schema, run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "approvals.show", space: SpaceOf::Object(space_of_artifact) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "approvals.approve", method: Method::Post, path: "/api/approvals/{artifact}", status: 200,
        description: "Approves an artifact under every applicable rule still open whose role the caller holds \
            where the artifact lives. 403 for whoever wrote the artifact or holds no such role, 422 when no rule \
            applies or its type cannot be approved, 409 when nothing is left to approve.",
        input_schema: document_schema, run: run_approve,
    }
}
inventory::submit! { CommandSpace { command: "approvals.approve", space: SpaceOf::Object(space_of_artifact) } }

/// The space a new rule names; `404` for one the caller does not see.
fn space_of_input(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        match call.input.get("space").and_then(Value::as_u64) {
            Some(space_id) => Ok(Some(crate::spaces::require_visible(call.user.id, space_id).await?.id)),
            None => Ok(None),
        }
    })
}

fn space_of_rule_call(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move { space_of_rule(call.user.id, call.id("rule_id")?).await })
}

/// The space of the artifact; `404` for one the caller does not see.
fn space_of_artifact(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let artifact = call.input.get("artifact").and_then(Value::as_str).unwrap_or_default();
        crate::bundles::workflows::space_of(call.user.id, artifact).await
    })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "rules": to_json(index(call.user.id).await?)? })) })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    role_id: u64,
    artifact_type: Option<String>,
    space: Option<u64>,
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        to_json(create(call.user.id, input.role_id, input.artifact_type.as_deref(), input.space).await?)
    })
}

fn run_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let rule_id = call.id("rule_id")?;
        delete(call.user.id, rule_id).await?;
        Ok(json!({ "deleted": rule_id }))
    })
}

#[derive(Debug, Deserialize)]
struct DocumentInput {
    artifact: String,
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: DocumentInput = call.input()?;
        to_json(status(call.user.id, &input.artifact).await?)
    })
}

fn run_approve(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: DocumentInput = call.input()?;
        to_json(approve(call.user.id, &input.artifact).await?)
    })
}
