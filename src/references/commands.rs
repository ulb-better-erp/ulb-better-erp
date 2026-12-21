//! Commands of references and badges: one implementation each, reached
//! through REST and MCP alike (`registry`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_core::reference as rules;
use ulb_core::registry::CORE;

use super::links::{link, links_of, unlink};
use super::resolve;
use crate::registry::{Call, Command, CommandFuture, Method};

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.resolve",
        method: Method::Get,
        path: "/api/references",
        status: 200,
        description: "Resolves the artifact IDs (such as WI-405) found in `ids` to badges with a short info. \
            Returns only artifacts the caller may see; an unknown ID and a hidden one are both left out. \
            At most 50 distinct IDs.",
        input_schema: || json!({
            "type": "object",
            "properties": { "ids": { "type": "string", "description": "Text with IDs, e.g. `WI-405,ORG-3`" } },
            "required": ["ids"],
            "additionalProperties": false,
        }),
        run: resolve_ids,
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.show",
        method: Method::Get,
        path: "/api/references/{reference}",
        status: 200,
        description: "Shows the badge of one artifact and every link to another artifact the caller may see. \
            404 when the artifact does not exist or is not visible.",
        input_schema: || json!({
            "type": "object",
            "properties": { "reference": { "type": "string", "description": "Artifact ID, e.g. `ORG-3`" } },
            "required": ["reference"],
            "additionalProperties": false,
        }),
        run: show,
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.links.store",
        method: Method::Post,
        path: "/api/references/{reference}/links",
        status: 201,
        description: "Links two artifacts; the link shows on both. The caller must see both. \
            404 for an unknown or hidden artifact, 422 for a link to itself or a pair linked already.",
        input_schema: link_schema,
        run: store,
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.links.destroy",
        method: Method::Delete,
        path: "/api/references/{reference}/links/{to}",
        status: 200,
        description: "Removes the link between two artifacts. The caller must see both. \
            404 for an unknown or hidden artifact or a link that does not exist.",
        input_schema: link_schema,
        run: destroy,
    }
}

fn link_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "reference": { "type": "string", "description": "Artifact ID, e.g. `ORG-3`" },
            "to": { "type": "string", "description": "Artifact ID of the other end, e.g. `WI-405`" },
        },
        "required": ["reference", "to"],
        "additionalProperties": false,
    })
}

/// IDs always contain letters, so the registry passes them as strings; a
/// bare number is no ID and reads as an empty text.
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ids {
    ids: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct One {
    reference: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    reference: Value,
    to: Value,
}

fn resolve_ids(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: Ids = call.input()?;
        let ids = rules::distinct_ids(text(&input.ids)).map_err(|error| laravel::abort_with(422, error.to_string()))?;
        let badges = resolve(call.user.id, &ids).await?;
        Ok(json!({ "badges": badges }))
    })
}

fn show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: One = call.input()?;
        let (badge, links) = links_of(call.user.id, text(&input.reference))
            .await?
            .map_err(super::links::Refusal::into_error)?;
        Ok(json!({ "badge": badge, "links": links }))
    })
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: Pair = call.input()?;
        let link = link(call.user.id, text(&input.reference), text(&input.to))
            .await?
            .map_err(super::links::Refusal::into_error)?;
        Ok(json!({ "link": link }))
    })
}

fn destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: Pair = call.input()?;
        unlink(call.user.id, text(&input.reference), text(&input.to))
            .await?
            .map_err(super::links::Refusal::into_error)?;
        Ok(json!({ "deleted": true }))
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.class.update",
        method: Method::Put,
        path: "/api/references/{reference}/class",
        status: 200,
        description: "Sets the confidentiality class (V1 to V3) of an ERP artefact such as REQ-12 (CLS-02). \
            Whoever may edit the artefact raises it at once; below the artefact's default it is refused (422) \
            until a second person approves. 404 for an unknown or hidden artefact, 403 without the right to edit.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "reference": { "type": "string", "description": "Artifact ID, e.g. `REQ-12`" },
                "class": { "type": "string", "enum": ["V1", "V2", "V3"] },
            },
            "required": ["reference", "class"],
            "additionalProperties": false,
        }),
        run: update_class,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClassInput {
    reference: Value,
    class: String,
}

fn update_class(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ClassInput = call.input()?;
        let view = super::classes::set_class(call.user.id, text(&input.reference), &input.class).await?;
        Ok(json!({ "class": view }))
    })
}
