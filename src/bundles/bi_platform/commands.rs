//! The commands of the bundle `bi-platform`: one implementation each for
//! REST and MCP (`okf/architecture/registry.md`).

use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_bi_platform::DatasetInput;

use super::{KEY, index, show, store};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn key_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "key": { "type": "string", "pattern": "^[a-z][a-z0-9_]{0,63}$" } },
        "required": ["key"],
        "additionalProperties": false,
    })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "pattern": "^[a-z][a-z0-9_]{0,63}$", "description": "snake_case, such as lead_time_per_team" },
            "title": { "type": "string", "minLength": 1, "maxLength": 200 },
            "description": { "type": "string", "maxLength": 2000 },
            "sources": {
                "type": "array", "minItems": 1, "maxItems": 50,
                "items": { "type": "string", "description": "Catalog reference kind:namespace/name, such as component:default/opac" },
                "description": "The catalog services the dataset is computed from; their data class decides who sees it"
            },
        },
        "required": ["key", "title", "sources"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.datasets.index", method: Method::Get, path: "/api/bi/datasets", status: 200,
        description: "Lists the BI datasets the caller may see: the zone admits the highest data class of their \
            source services and the caller's clearance on each service's owning unit reaches its class. Hidden \
            datasets are left out without a count.",
        input_schema: no_input, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.datasets.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.datasets.index", reason: "a dataset names a title and catalog services, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.datasets.show", method: Method::Get, path: "/api/bi/datasets/{key}",
        status: 200,
        description: "Shows one BI dataset: title, description, source services and its data class. 404 when it \
            is missing or the caller may not see it.",
        input_schema: key_schema, run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.datasets.show", space: SpaceOf::Object(no_space_of_dataset) } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.datasets.show", reason: "a dataset names a title and catalog services, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.datasets.store", method: Method::Post, path: "/api/bi/datasets", status: 201,
        description: "Registers a BI dataset with the catalog services it is computed from (at least one). Needs \
            bi_platform.manage on the root; 409 when the key exists.",
        input_schema: store_schema, run: run_store,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.datasets.store", space: SpaceOf::Instance } }

fn name_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "name": { "type": "string", "pattern": "^[a-z][a-z0-9_]{0,62}$" } },
        "required": ["name"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.models.index", method: Method::Get, path: "/api/bi/models", status: 200,
        description: "Lists the models of the semantic layer the caller may ask questions about: their measures \
            (with aggregate), dimensions, time grains, descriptions and synonyms. Only models whose dataset the \
            caller may see (data class of its source services); no table, column or SQL.",
        input_schema: no_input, run: run_models,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.models.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.models.index", reason: "models name measures and dimensions, never an account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.models.show", method: Method::Get, path: "/api/bi/models/{name}", status: 200,
        description: "Shows one model of the semantic layer: measures, dimensions, time grains, descriptions and \
            synonyms. 404 when it is missing or its dataset is hidden from the caller.",
        input_schema: name_schema, run: run_model,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.models.show", space: SpaceOf::Object(no_space_of_model) } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.models.show", reason: "models name measures and dimensions, never an account" }
}

fn name_of(call: &Call) -> laravel::Result<String> {
    call.input
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| laravel::abort(404))
}

fn no_space_of_model(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        super::semantic::model(call.user.id, &name_of(call)?).await?;
        Ok(None)
    })
}

fn run_models(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "models": to_json(super::semantic::index(call.user.id).await?)? })) })
}

fn run_model(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(super::semantic::show(call.user.id, &name_of(&call)?).await?) })
}

fn key_of(call: &Call) -> laravel::Result<String> {
    call.input
        .get("key")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| laravel::abort(404))
}

/// Datasets live in no space; `404` before the switch check for one the
/// caller may not see, so the switch refusal tells nobody it exists.
fn no_space_of_dataset(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        show(call.user.id, &key_of(call)?).await?;
        Ok(None)
    })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "datasets": to_json(index(call.user.id).await?)? })) })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(show(call.user.id, &key_of(&call)?).await?) })
}

#[derive(Debug, Deserialize)]
struct StoreInput {
    key: String,
    title: String,
    #[serde(default)]
    description: String,
    sources: Vec<String>,
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        to_json(
            store(
                call.user.id,
                &DatasetInput {
                    key: input.key,
                    title: input.title,
                    description: input.description,
                    sources: input.sources,
                },
            )
            .await?,
        )
    })
}
