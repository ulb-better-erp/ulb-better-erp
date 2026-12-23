//! The commands for pipelines of the bundle `bi-platform` (#421): one
//! implementation each for REST and MCP (`okf/architecture/registry.md`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::KEY;
use super::deploy::{deploy, deployed};
use super::git::propose;
use super::pipelines::{diff, export, import_on, index, restore, show, versions};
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

/// The deploy's input: the version is required, the one the reviewer saw
/// (#866): versions are append-only, so the number pins the content.
fn deploy_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "pattern": KEY_PATTERN },
            "version": { "type": "integer", "minimum": 1, "description": "The version the reviewer saw" },
        },
        "required": ["key", "version"],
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
            "base": {
                "type": "integer", "minimum": 0,
                "description": "The version the file was made from, 0 for a new pipeline: 409 when another one is the latest"
            },
        },
        "required": ["file"],
        "additionalProperties": false,
    })
}

fn propose_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "pattern": KEY_PATTERN },
            "file": {
                "type": "string", "minLength": 1, "maxLength": ulb_bundle_bi_platform::pipeline::MAX_BYTES,
                "description": "The new pipeline file (Python, format ulb-pipeline/1); its header names the same key"
            },
        },
        "required": ["key", "file"],
        "additionalProperties": false,
    })
}

fn diff_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "pattern": KEY_PATTERN },
            "from": { "type": "integer", "minimum": 1, "description": "The older version" },
            "to": { "type": "integer", "minimum": 1, "description": "The newer version; the latest when left out" },
        },
        "required": ["key", "from"],
        "additionalProperties": false,
    })
}

fn restore_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "key": { "type": "string", "pattern": KEY_PATTERN },
            "number": { "type": "integer", "minimum": 1, "description": "The version to save again" },
        },
        "required": ["key", "number"],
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
inventory::submit! { super::Write("bi_platform.pipelines.import") }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.deploy", method: Method::Post,
        path: "/api/bi/pipelines/{key}/deployments", status: 201,
        description: "Deploys the named pipeline version so that Airflow runs it. Needs \
            bi_platform.pipelines.deploy on the root and is refused for anyone who authored a version since the \
            last deployed one (four eyes). 422 when the stored version fails today's checks, or when the deployed pipelines would no longer form one graph: a table written by two \
            pipelines, an input no deployed pipeline writes, a Python node. 404 when missing or hidden.",
        input_schema: deploy_schema, run: run_deploy,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.deploy", space: SpaceOf::Object(no_space_of_pipeline) } }
inventory::submit! { super::Write("bi_platform.pipelines.deploy") }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.deployed", method: Method::Get, path: "/api/bi/deployed-pipelines",
        status: 200,
        description: "Lists the deployed pipelines the caller may see, each with its deployed version, spec and \
            the table every node writes (gold in the schema of its computed class). The DAG factory of Airflow \
            reads this with its technical account, which gets a pipeline only up to the clearance of the \
            connection `bi-warehouse`; `complete` says whether the caller sees every deployed pipeline below \
            that clearance, and only then does Airflow drop tables no listed pipeline writes.",
        input_schema: no_input, run: run_deployed,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.deployed", space: SpaceOf::Instance } }
inventory::submit! { ShowsNoPersons { command: "bi_platform.pipelines.deployed", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.diff", method: Method::Get, path: "/api/bi/pipelines/{key}/diff",
        status: 200,
        description: "Lists what changed between two versions of a pipeline (to the latest when no `to` is \
            given): header fields first, then removed nodes, then the nodes of the newer version with each \
            changed field. 404 when the pipeline or a version is missing or hidden.",
        input_schema: diff_schema, run: run_diff,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.diff", space: SpaceOf::Object(no_space_of_pipeline) } }
inventory::submit! { ShowsNoPersons { command: "bi_platform.pipelines.diff", reason: NO_PERSONS } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.restore", method: Method::Post,
        path: "/api/bi/pipelines/{key}/restore", status: 201,
        description: "Saves the file of an older version again as the next version; the history is never \
            changed. Needs bi_platform.pipelines.author on the root (and .python for a Python node); the old \
            file must pass today's rules (422). 404 when the pipeline or the version is missing or hidden.",
        input_schema: restore_schema, run: run_restore,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.restore", space: SpaceOf::Object(no_space_for_author) } }
inventory::submit! { super::Write("bi_platform.pipelines.restore") }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.pipelines.propose", method: Method::Post,
        path: "/api/bi/pipelines/{key}/merge-requests", status: 202,
        description: "Proposes a new file for a pipeline as a merge request in the configured GitLab repository \
            instead of saving a version (the way to change a Git-linked pipeline; the merge imports it). Needs \
            bi_platform.pipelines.author on the root and the clearance for every source service; 404 when the \
            pipeline is hidden, 422 for the file's problems or a header key other than `key`, 409 when Git sync \
            is not configured, 429 over 20 proposals per hour. The merge request opens through the outbox: the \
            answer names the branch and the state `pending`.",
        input_schema: propose_schema, run: run_propose,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.pipelines.propose", space: SpaceOf::Object(no_space_for_author) } }
inventory::submit! { super::Write("bi_platform.pipelines.propose") }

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

/// Pipelines live in no space. Unlike [`no_space_of_pipeline`] this
/// looks nothing up: the command answers `403` without the author key
/// first, then `404` for a hidden or missing pipeline, as an import does.
fn no_space_for_author(_call: &Call) -> SpaceFuture<'_> {
    Box::pin(async { Ok(None) })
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
    base: Option<i64>,
}

fn run_import(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ImportInput = call.input()?;
        to_json(import_on(call.user.id, &input.file, input.base).await?)
    })
}

fn run_deploy(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ExportInput = call.input()?;
        to_json(deploy(call.user.id, &input.key, input.version).await?)
    })
}

fn run_deployed(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (pipelines, complete) = deployed(call.user.id).await?;
        Ok(json!({ "pipelines": to_json(pipelines)?, "complete": complete }))
    })
}

#[derive(Debug, Deserialize)]
struct DiffInput {
    key: String,
    from: i64,
    to: Option<i64>,
}

fn run_diff(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: DiffInput = call.input()?;
        to_json(diff(call.user.id, &input.key, input.from, input.to).await?)
    })
}

#[derive(Debug, Deserialize)]
struct RestoreInput {
    key: String,
    number: i64,
}

fn run_restore(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: RestoreInput = call.input()?;
        to_json(restore(call.user.id, &input.key, input.number).await?)
    })
}

#[derive(Debug, Deserialize)]
struct ProposeInput {
    key: String,
    file: String,
}

fn run_propose(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ProposeInput = call.input()?;
        to_json(propose(call.user.id, &input.key, &input.file).await?)
    })
}
