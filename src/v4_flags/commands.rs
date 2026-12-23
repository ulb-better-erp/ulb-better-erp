//! Commands of the flag "möglicherweise V4": one implementation each,
//! reached through REST and MCP alike (`registry`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_core::registry::CORE;

use super::{delete, flag, flagged, lower};
use crate::registry::{Call, Command, CommandFuture, Method};

fn reference_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "reference": { "type": "string", "description": "Artifact ID, e.g. `ORG-3`" } },
        "required": ["reference"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "v4.flags.index",
        method: Method::Get,
        path: "/api/v4-flags",
        status: 200,
        description: "Lists every artifact flagged as possibly V4, oldest first, with who flagged it and the \
            classes it may be lowered to. Only for the review role (key core.v4.review), else 403.",
        input_schema: || json!({ "type": "object", "additionalProperties": false }),
        run: index,
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "v4.flags.store",
        method: Method::Post,
        path: "/api/v4-flags",
        status: 201,
        description: "Flags an artifact the caller sees as possibly V4 (data the university must not process). \
            It is hidden at once for every account without the review role, the caller included. \
            An organisation unit is flagged only by its members or from a unit above it. \
            404 for an unknown or hidden artifact and for a unit of others, 409 if it is flagged already.",
        input_schema: reference_schema,
        run: store,
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "v4.flags.delete",
        method: Method::Post,
        path: "/api/v4-flags/{reference}/delete",
        status: 200,
        description: "The review role deletes a flagged artifact: it stays hidden for everyone. \
            403 without the review key, 404 if the artifact is not flagged.",
        input_schema: reference_schema,
        run: destroy,
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "v4.flags.lower",
        method: Method::Post,
        path: "/api/v4-flags/{reference}/lower",
        status: 200,
        description: "The review role lowers a flagged artifact to a class the zone admits and the type allows \
            (see `lower_to` of v4.flags.index); the artifact is visible again. 403 without the review key, \
            404 if it is not flagged, 422 for another class.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "reference": { "type": "string", "description": "Artifact ID, e.g. `ORG-3`" },
                "class": { "type": "string", "enum": ["V1", "V2", "V3"], "description": "The new class" },
            },
            "required": ["reference", "class"],
            "additionalProperties": false,
        }),
        run: lower_to,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct One {
    reference: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lowering {
    reference: Value,
    class: Value,
}

/// IDs always contain letters, so the registry passes them as strings.
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let flags = flagged(call.user.id).await?.map_err(super::Refusal::into_error)?;
        Ok(json!({ "flags": flags }))
    })
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: One = call.input()?;
        let reference = flag(call.user.id, text(&input.reference))
            .await?
            .map_err(super::Refusal::into_error)?;
        Ok(json!({ "flagged": reference }))
    })
}

fn destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: One = call.input()?;
        let reference = delete(call.user.id, text(&input.reference))
            .await?
            .map_err(super::Refusal::into_error)?;
        Ok(json!({ "deleted": reference }))
    })
}

fn lower_to(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: Lowering = call.input()?;
        let reference = lower(call.user.id, text(&input.reference), text(&input.class))
            .await?
            .map_err(super::Refusal::into_error)?;
        Ok(json!({ "lowered": reference, "class": text(&input.class) }))
    })
}
