//! The commands for pipelines of the bundle `bi-platform` (#421): one
//! implementation each for REST and MCP (`okf/architecture/registry.md`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::KEY;
use super::deploy::{deploy, deployed};
use super::pipelines::{export, import, index, show, versions};
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceFuture, SpaceOf, to_json,
};

/// The pattern of a pipeline key (`ulb_pipeline` checks the rest).
const KEY_PATTERN: &str = "^[a-z][a-z0-9_]{2,40}$";

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn key_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "key": { "type": "string", "pattern": KEY_PATTERN } },
        "required": ["key"],
        "additionalProperties": false,
    })
}

fn export_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "pattern": KEY_PATTERN },
            "version": { "type": "integer", "minimum": 1, "description": "The version; the latest when left out" },
        },
        "required": ["key"],
        "additionalProperties": false,
    })
}

fn import_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "file": {
                "type": "string", "minLength": 1, "maxLength": ulb_bundle_bi_platform::pipeline::MAX_BYTES,
                "description": "The pipeline file (Python, format ulb-pipeline/1), as written in an IDE or exported"
            },
        },
        "required": ["file"],
        "additionalProperties": false,
    })
}

const NO_PERSONS: &str = "a pipeline names nodes, SQL and catalog services; its author is an account id only";

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.index", method: Method::Get, path: "/api/bi/pipelines", status: 200,
        description: "Lists the warehouse pipelines the caller may see: bi_platform.pipelines.view or .author on the \
            root, and the clearance for the data class of every source service of every version. Hidden \
            pipelines are left out without a count.",
        input_schema: no_input, run: run_index,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.index", space: SpaceOf::Instance } }
inventory::submit! { ShowsNoPersons { command: "bi_platform.pipelines.index", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.show", method: Method::Get, path: "/api/bi/pipelines/{key}",
        status: 200,
        description: "Shows one warehouse pipeline: title, latest version, schedule, source services and data \
            class. 404 when it is missing or the caller may not see it.",
        input_schema: key_schema, run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.show", space: SpaceOf::Object(no_space_of_pipeline) } }
inventory::submit! { ShowsNoPersons { command: "bi_platform.pipelines.show", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.export", method: Method::Get, path: "/api/bi/pipelines/{key}/file",
        status: 200,
        description: "Returns the canonical Python file and the spec of a pipeline version (the latest when no \
            version is given), to open in an IDE. 404 when missing or hidden.",
        input_schema: export_schema, run: run_export,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.export", space: SpaceOf::Object(no_space_of_pipeline) } }
inventory::submit! { ShowsNoPersons { command: "bi_platform.pipelines.export", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.versions", method: Method::Get,
        path: "/api/bi/pipelines/{key}/versions", status: 200,
        description: "Lists the versions of a pipeline, newest first: number, title, author id and time. \
            Versions are never changed or deleted. 404 when missing or hidden.",
        input_schema: key_schema, run: run_versions,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.versions", space: SpaceOf::Object(no_space_of_pipeline) } }
inventory::submit! { ShowsNoPersons { command: "bi_platform.pipelines.versions", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.import", method: Method::Post, path: "/api/bi/pipelines",
        status: 201,
        description: "Saves a pipeline file as the next version of the pipeline its header names (a new pipeline \
            for a new key). The file is read, never run, and stored in its canonical form. Needs \
            bi_platform.pipelines.author on the root and the clearance for every source service; 422 lists \
            the file's problems with their lines.",
        input_schema: import_schema, run: run_import,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.import", space: SpaceOf::Instance } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.deploy", method: Method::Post,
        path: "/api/bi/pipelines/{key}/deployments", status: 201,
        description: "Deploys a pipeline version (the latest when no version is given) so that Airflow runs it. \
            Needs bi_platform.pipelines.deploy on the root and is refused for the version's own author (four \
            eyes). 422 when the deployed pipelines would no longer form one graph: a table written by two \
            pipelines, an input no deployed pipeline writes, a Python node. 404 when missing or hidden.",
        input_schema: export_schema, run: run_deploy,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.deploy", space: SpaceOf::Object(no_space_of_pipeline) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.deployed", method: Method::Get, path: "/api/bi/deployed-pipelines",
        status: 200,
        description: "Lists the deployed pipelines the caller may see, each with its deployed version, spec and \
            the table every node writes (gold in the schema of its computed class). The DAG factory of Airflow \
            reads this with its technical account.",
        input_schema: no_input, run: run_deployed,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.deployed", space: SpaceOf::Instance } }
inventory::submit! { ShowsNoPersons { command: "bi_platform.pipelines.deployed", reason: NO_PERSONS } }

fn key_of(call: &Call) -> laravel::Result<String> {
    call.input
        .get("key")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| laravel::abort(404))
}

/// Pipelines live in no space; `404` before the switch check for one the
/// caller may not see, so the switch refusal tells nobody it exists.
fn no_space_of_pipeline(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        show(call.user.id, &key_of(call)?).await?;
        Ok(None)
    })
}

fn run_index(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "pipelines": to_json(index(call.user.id).await?)? })) })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(show(call.user.id, &key_of(&call)?).await?) })
}

fn run_versions(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "versions": to_json(versions(call.user.id, &key_of(&call)?).await?)? })) })
}

#[derive(Debug, Deserialize)]
struct ExportInput {
    key: String,
    version: Option<i64>,
}

fn run_export(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ExportInput = call.input()?;
        to_json(export(call.user.id, &input.key, input.version).await?)
    })
}

#[derive(Debug, Deserialize)]
struct ImportInput {
    file: String,
}

fn run_import(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ImportInput = call.input()?;
        to_json(import(call.user.id, &input.file).await?)
    })
}

fn run_deploy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ExportInput = call.input()?;
        to_json(deploy(call.user.id, &input.key, input.version).await?)
    })
}

fn run_deployed(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "pipelines": to_json(deployed(call.user.id).await?)? })) })
}
