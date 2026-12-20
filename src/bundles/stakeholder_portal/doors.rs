//! The doors to the parties of a requirement (#76; STK-02, STK-05): who
//! sees its space reads them, a writer names them. The rules and the
//! storage are the bundle `requirements`' (`requirements::parties`).

use serde::Deserialize;
use serde_json::json;
use ulb_bundle_requirements::parties::MAX_STAKEHOLDERS;

use super::KEY;
use crate::bundles::requirements::parties::{list, update};
use crate::bundles::requirements::visible;
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceFuture, SpaceOf, to_json};

/// The space of the requirement for who sees it; `404` alike for an
/// unknown one and a hidden one.
fn requirement_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let (_, space) = visible(call.user.id, call.id("requirement_id")?).await?;
        Ok(Some(space.id))
    })
}

fn id_schema() -> serde_json::Value {
    json!({ "type": "integer", "minimum": 1 })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "stakeholder_portal.parties", method: Method::Get,
        path: "/api/requirements/{requirement_id}/parties", status: 200,
        description: "The accounts named as the requirement's stakeholders and product owner (STK-02, STK-05), with \
                      the names of those the caller sees; for a writer also the persons they may name. They read the requirement and its \
                      stages, never the team's work items. For who sees the requirement's space.",
        input_schema: || json!({
            "type": "object",
            "properties": { "requirement_id": id_schema() },
            "required": ["requirement_id"],
        }),
        run: run_list,
    }
}
inventory::submit! {
    CommandSpace { command: "stakeholder_portal.parties", space: SpaceOf::Object(requirement_space) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "stakeholder_portal.parties.update", method: Method::Put,
        path: "/api/requirements/{requirement_id}/parties", status: 200,
        description: "Names the requirement's stakeholders (account ids, at most 20) and its product owner (an \
                      account id or null), replacing the ones named before. Only persons the caller sees or who \
                      submitted a requirement to the space can be named. Needs requirements.write.",
        input_schema: || json!({
            "type": "object",
            "properties": {
                "requirement_id": id_schema(),
                "stakeholders": { "type": "array", "items": id_schema(), "maxItems": MAX_STAKEHOLDERS },
                "product_owner": { "type": ["integer", "null"], "minimum": 1 },
            },
            "required": ["requirement_id", "stakeholders"],
            "additionalProperties": false,
        }),
        run: run_update,
    }
}
inventory::submit! {
    CommandSpace { command: "stakeholder_portal.parties.update", space: SpaceOf::Object(requirement_space) }
}

fn run_list(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(list(call.user.id, call.id("requirement_id")?).await?) })
}

#[derive(Debug, Deserialize)]
struct UpdateInput {
    #[serde(default)]
    stakeholders: Option<Vec<u64>>,
    #[serde(default)]
    product_owner: Option<u64>,
}

fn run_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: UpdateInput = call.input()?;
        let stakeholders = input.stakeholders.unwrap_or_default();
        to_json(
            update(
                call.user.id,
                call.id("requirement_id")?,
                &stakeholders,
                input.product_owner,
            )
            .await?,
        )
    })
}
