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
            Whoever may edit the artefact raises it at once, and lowers it at once down to its default. Below the \
            default, give a `reason`: the lowering then waits until a second person approves it \
            (`references.class.approve`); without a reason it is refused (422). 404 for an unknown or hidden \
            artefact, 403 without the right to edit, 409 while another lowering waits.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "reference": { "type": "string", "description": "Artifact ID, e.g. `REQ-12`" },
                "class": { "type": "string", "enum": ["V1", "V2", "V3"] },
                "reason": {
                    "type": "string",
                    "maxLength": super::lowering::MAX_REASON,
                    "description": "Why the class goes below the default; only for such a lowering",
                },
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
    reason: Option<String>,
}

fn update_class(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ClassInput = call.input()?;
        let reference = text(&input.reference);
        let view = match input.reason.as_deref() {
            Some(reason) => super::lowering::request(call.user.id, reference, &input.class, Some(reason)).await?,
            None => super::classes::set_class(call.user.id, reference, &input.class).await?,
        };
        Ok(json!({ "class": view }))
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.class.approve",
        method: Method::Post,
        path: "/api/references/{reference}/class/approve",
        status: 200,
        description: "Approves the lowering of an artefact's class that waits (CLS-02.7): the class goes down. \
            The approver may edit the artefact, is not the person who asked and names the request they read. 404 \
            for an unknown or hidden artefact or without a waiting lowering, 403 without the right to edit or for \
            the person who asked, 409 when another request waits now.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "reference": { "type": "string", "description": "Artifact ID, e.g. `REQ-12`" },
                "request_id": {
                    "type": "integer",
                    "minimum": 1,
                    "description": "The waiting lowering as `references.class.request` showed it",
                },
            },
            "required": ["reference", "request_id"],
            "additionalProperties": false,
        }),
        run: approve_class,
    }
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.class.withdraw",
        method: Method::Delete,
        path: "/api/references/{reference}/class/request",
        status: 200,
        description: "Withdraws the lowering of an artefact's class that waits (CLS-02.7); whoever may edit the \
            artefact withdraws it. 404 for an unknown or hidden artefact or without a waiting lowering, 403 \
            without the right to edit.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "reference": { "type": "string", "description": "Artifact ID, e.g. `REQ-12`" },
            },
            "required": ["reference"],
            "additionalProperties": false,
        }),
        run: withdraw_class,
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReferenceInput {
    reference: Value,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DismissInput {
    reference: Value,
    kinds: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ApproveInput {
    reference: Value,
    request_id: u64,
}

fn approve_class(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ApproveInput = call.input()?;
        let view = super::lowering::approve(call.user.id, text(&input.reference), input.request_id).await?;
        Ok(json!({ "class": view }))
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.class.request",
        method: Method::Get,
        path: "/api/references/{reference}/class/request",
        status: 200,
        description: "The lowering of an artefact's class that waits for a second person (CLS-02.7), or null: its \
            id, the class asked for, the reason and whether the reader asked; it names no person. Only for who \
            may edit the artefact: 404 for an unknown or hidden artefact, 403 without the right to edit.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "reference": { "type": "string", "description": "Artifact ID, e.g. `REQ-12`" },
            },
            "required": ["reference"],
            "additionalProperties": false,
        }),
        run: waiting_class,
    }
}

inventory::submit! {
    crate::registry::ShowsNoPersons {
        command: "references.class.request",
        reason: "a lowering request names its class, reason and whether the reader asked, never who asked",
    }
}

fn waiting_class(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ReferenceInput = call.input()?;
        let waiting = super::lowering::waiting(call.user.id, text(&input.reference)).await?;
        Ok(json!({ "waiting": waiting }))
    })
}

fn withdraw_class(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ReferenceInput = call.input()?;
        let view = super::lowering::withdraw(call.user.id, text(&input.reference)).await?;
        Ok(json!({ "class": view }))
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "references.class.proposal.dismiss",
        method: Method::Delete,
        path: "/api/references/{reference}/class/proposal",
        status: 200,
        description: "Dismisses what the personal data check proposes for an artefact (CLS-02.8): the class stays, \
            and the kinds of personal data found propose nothing again; a kind found later proposes again. \
            Accepting the proposal is setting the class (references.class.update). 404 for an unknown or hidden \
            artefact or without a proposal, 403 without the right to edit, 409 when the proposal names other \
            kinds than given (something was found since it was shown).",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "reference": { "type": "string", "description": "Artifact ID, e.g. `REQ-12`" },
                "kinds": {
                    "type": "string",
                    "maxLength": 255,
                    "description": "The kinds of personal data the proposal named when shown, comma separated, \
                        e.g. `mail,name`; 409 if it names others now",
                },
            },
            "required": ["reference", "kinds"],
            "additionalProperties": false,
        }),
        run: dismiss_proposal,
    }
}

fn dismiss_proposal(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: DismissInput = call.input()?;
        let view = super::personal_data::dismiss(call.user.id, text(&input.reference), &input.kinds).await?;
        Ok(json!({ "class": view }))
    })
}
