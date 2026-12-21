//! The commands for secrets of warehouse imports (PIPE-16, #767): one
//! implementation each for REST and MCP (`okf/architecture/registry.md`).
//! No command answers a value.

use serde_json::{Value, json};

use super::super::KEY;
use super::secrets::{MAX_VALUE_BYTES, NAME_PATTERN, destroy, index, store};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, NeverForAgent, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "pattern": NAME_PATTERN },
            "class": { "type": "string", "enum": ["V1", "V2", "V3"], "description": "The data class of the sources that use it" },
            "secret_value": {
                "type": "string", "minLength": 1, "maxLength": MAX_VALUE_BYTES,
                "description": "The value; never shown again, encrypted at rest"
            },
        },
        "required": ["name", "class", "secret_value"],
        "additionalProperties": false,
    })
}

fn name_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "key": { "type": "string", "pattern": NAME_PATTERN } },
        "required": ["key"],
        "additionalProperties": false,
    })
}

/// Secrets live in no space; the command answers `403` without the author
/// key first, then `404` for a hidden or missing secret.
fn no_space_of_secret(_call: &Call) -> SpaceFuture<'_> {
    Box::pin(async { Ok(None) })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(index(call.user.id).await?) })
}

fn run_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        // Read by hand: a decoding error would quote a value of the wrong type.
        let text = |field: &str| call.input.get(field).and_then(Value::as_str);
        let (Some(name), Some(class), Some(value)) = (text("name"), text("class"), text("secret_value")) else {
            return Err(laravel::abort_with(422, "name, class and secret_value are texts"));
        };
        to_json(store(call.user.id, name, class, value).await?)
    })
}

fn run_destroy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let name = call
            .input
            .get("key")
            .and_then(Value::as_str)
            .ok_or_else(|| laravel::abort(404))?
            .to_owned();
        Ok(json!({ "name": destroy(call.user.id, &name).await? }))
    })
}

const NO_PERSONS: &str = "a secret shows its name, class and the account id that changed it last, never its value";

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.secrets.index", method: Method::Get, path: "/api/bi/secrets", status: 200,
        description: "Lists the secrets of warehouse imports the caller may see (bi_platform.pipelines.author on the \
            root and the clearance for their class): name, class, who changed it last and when. Never a value.",
        input_schema: no_input, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.secrets.index", space: SpaceOf::Instance } }
inventory::submit! { ShowsNoPersons { command: "bi_platform.secrets.index", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.secrets.store", method: Method::Post, path: "/api/bi/secrets", status: 200,
        description: "Creates a secret for warehouse imports or replaces its class and value. The value is \
            encrypted at rest and never shown again. Needs bi_platform.pipelines.author on the root and the \
            clearance for the class (403).",
        input_schema: store_schema, run: run_store,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.secrets.store", space: SpaceOf::Instance } }
inventory::submit! {
    NeverForAgent { command: "bi_platform.secrets.store", reason: "its input is the secret value (PIPE-16.3)" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.secrets.destroy", method: Method::Delete, path: "/api/bi/secrets/{key}",
        status: 200,
        description: "Deletes a secret of warehouse imports. 403 without bi_platform.pipelines.author on the root; \
            404 when it is missing or above the caller's clearance.",
        input_schema: name_schema, run: run_destroy,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.secrets.destroy", space: SpaceOf::Object(no_space_of_secret) } }
