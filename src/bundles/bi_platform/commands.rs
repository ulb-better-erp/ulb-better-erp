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
inventory::submit! { super::Write("bi_platform.datasets.store") }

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

fn query_schema() -> Value {
    ulb_bundle_bi_platform::query::schema()
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.query", method: Method::Post, path: "/api/bi/query", status: 200,
        description: "Answers a question on the gold layer: measures of one semantic model, grouped by its \
            dimensions and time grain, filtered by dimension values and a time range. No SQL: the server \
            compiles bound SQL from the model and runs it with the read role of the model's data class. 404 \
            when the model is missing or its dataset is hidden from the caller; 422 names the path and rule \
            the input breaks.",
        input_schema: query_schema, run: run_query,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.query", space: SpaceOf::Instance } }

fn run_query(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input = call.input.clone();
        to_json(super::query::run(call.user.id, &input).await?)
    })
}

// Dashboards (#413) ----------------------------------------------------------

fn spec_property() -> Value {
    json!({ "type": "object", "description": "A dashboard spec ulb-dashboard/1; bi_platform.spec.schema gives its schema" })
}

fn origin_property() -> Value {
    json!({ "type": "string", "enum": super::dashboards::AUTHOR_ORIGINS, "description": "Who wrote the spec: builder or chat" })
}

fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn version_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn validate_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "spec": spec_property() },
        "required": ["spec"],
        "additionalProperties": false,
    })
}

fn dashboards_index_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "in_space": { "type": "integer", "minimum": 1, "description": "Only dashboards of this space" } },
        "additionalProperties": false,
    })
}

fn dashboard_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "dashboard_id": id_property(), "version": version_property() },
        "required": ["dashboard_id"],
        "additionalProperties": false,
    })
}

fn history_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "dashboard_id": id_property() },
        "required": ["dashboard_id"],
        "additionalProperties": false,
    })
}

fn diff_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "dashboard_id": id_property(), "from": version_property(), "to": version_property() },
        "required": ["dashboard_id", "from", "to"],
        "additionalProperties": false,
    })
}

fn dashboard_store_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space_id": id_property(), "spec": spec_property(), "origin": origin_property() },
        "required": ["space_id", "spec", "origin"],
        "additionalProperties": false,
    })
}

fn dashboard_save_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "dashboard_id": id_property(),
            "spec": spec_property(),
            "origin": origin_property(),
            "base": { "type": "integer", "minimum": 1, "description": "The version the author started from; 409 if it is no longer the latest" },
        },
        "required": ["dashboard_id", "spec", "origin"],
        "additionalProperties": false,
    })
}

fn restore_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "dashboard_id": id_property(), "version": version_property() },
        "required": ["dashboard_id", "version"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.spec.schema", method: Method::Get, path: "/api/bi/spec-schema", status: 200,
        description: "The JSON Schema of the dashboard spec ulb-dashboard/1: tiles with a query of one semantic \
            model and a chart block (kind, x, y, color). The rules the schema cannot say are checked by \
            bi_platform.spec.validate.",
        input_schema: no_input, run: run_spec_schema,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.spec.schema", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.spec.schema", reason: "a JSON Schema, the same for everyone" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.spec.validate", method: Method::Post, path: "/api/bi/spec/validate", status: 200,
        description: "Checks a dashboard spec against the schema and the semantic models the caller may see; \
            answers valid and every refusal with its path and fix, so it can be repaired in one round. Never \
            saves.",
        input_schema: validate_schema, run: run_validate,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.spec.validate", space: SpaceOf::Instance } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.dashboards.index", method: Method::Get, path: "/api/bi/dashboards", status: 200,
        description: "Lists the dashboards the caller may see, newest first: their space is visible and the caller \
            may see every model any of their versions names. in_space narrows to one space.",
        input_schema: dashboards_index_schema, run: run_dashboards,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.dashboards.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.dashboards.index", reason: "lists titles and version numbers, no author" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.dashboards.show", method: Method::Get, path: "/api/bi/dashboards/{dashboard_id}",
        status: 200,
        description: "Shows a dashboard: its spec at the latest version or at version, author, origin and time. \
            404 when it is missing or the caller may not see every model of every version.",
        input_schema: dashboard_schema, run: run_dashboard,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.dashboards.show", space: SpaceOf::Object(space_of_dashboard) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.dashboards.history", method: Method::Get,
        path: "/api/bi/dashboards/{dashboard_id}/versions", status: 200,
        description: "Lists every version of a dashboard, oldest first: number, origin (builder, chat, file, \
            restore), author and time. Versions are never changed.",
        input_schema: history_schema, run: run_history,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.dashboards.history", space: SpaceOf::Object(space_of_dashboard) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.dashboards.diff", method: Method::Get,
        path: "/api/bi/dashboards/{dashboard_id}/diff", status: 200,
        description: "Compares two versions of a dashboard: title, filters and each tile by id (added, removed, \
            changed title, query or chart).",
        input_schema: diff_schema, run: run_diff,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.dashboards.diff", space: SpaceOf::Object(space_of_dashboard) } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.dashboards.diff", reason: "names paths of the spec, no author" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.dashboards.store", method: Method::Post,
        path: "/api/spaces/{space_id}/bi-dashboards", status: 201,
        description: "Creates a dashboard in a space with the spec as version 1. Needs \
            bi_platform.dashboards.edit on the space's team; the spec must be valid with the models the caller \
            may see (422 lists every refusal).",
        input_schema: dashboard_store_schema, run: run_dashboard_store,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.dashboards.store", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.dashboards.save", method: Method::Post,
        path: "/api/bi/dashboards/{dashboard_id}/versions", status: 201,
        description: "Saves the spec as the next version of a dashboard; earlier versions stay unchanged. Needs \
            bi_platform.dashboards.edit on the space's team; 409 when base is no longer the latest version.",
        input_schema: dashboard_save_schema, run: run_dashboard_save,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.dashboards.save", space: SpaceOf::Object(space_of_dashboard) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.dashboards.restore", method: Method::Post,
        path: "/api/bi/dashboards/{dashboard_id}/restore", status: 201,
        description: "Restores an earlier version by saving a copy of it as the newest version (origin restore); \
            it must still be valid with the models the caller may see.",
        input_schema: restore_schema, run: run_restore,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.dashboards.restore", space: SpaceOf::Object(space_of_dashboard) } }

/// The space of the addressed dashboard; `404` before the switch check for
/// one the caller may not see.
pub(super) fn space_of_dashboard(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let (_, space) = super::dashboards::find(call.user.id, call.id("dashboard_id")?).await?;
        Ok(Some(space.id))
    })
}

fn version_of(call: &Call, name: &str) -> laravel::Result<Option<i32>> {
    match call.input.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_i64()
            .and_then(|number| i32::try_from(number).ok())
            .filter(|number| *number >= 1)
            .map(Some)
            .ok_or_else(|| laravel::abort_with(422, format!("{name}: a version number from 1"))),
    }
}

fn spec_of(call: &Call) -> Value {
    call.input.get("spec").cloned().unwrap_or(Value::Null)
}

fn origin_of(call: &Call) -> String {
    call.input
        .get("origin")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn run_spec_schema(_call: Call) -> CommandFuture {
    Box::pin(async move { Ok(ulb_bundle_bi_platform::spec::schema()) })
}

fn run_validate(call: Call) -> CommandFuture {
    Box::pin(async move { to_json(super::dashboards::validate(call.user.id, &spec_of(&call)).await?) })
}

fn run_dashboards(call: Call) -> CommandFuture {
    Box::pin(async move {
        let space = call.input.get("in_space").and_then(Value::as_u64);
        Ok(json!({ "dashboards": to_json(super::dashboards::index(call.user.id, space).await?)? }))
    })
}

fn run_dashboard(call: Call) -> CommandFuture {
    Box::pin(async move {
        let version = version_of(&call, "version")?;
        to_json(super::dashboards::show(call.user.id, call.id("dashboard_id")?, version).await?)
    })
}

fn run_history(call: Call) -> CommandFuture {
    Box::pin(async move {
        Ok(json!({ "versions": to_json(super::dashboards::history(call.user.id, call.id("dashboard_id")?).await?)? }))
    })
}

fn run_diff(call: Call) -> CommandFuture {
    Box::pin(async move {
        let (from, to) = (version_of(&call, "from")?, version_of(&call, "to")?);
        let (Some(from), Some(to)) = (from, to) else {
            return Err(laravel::abort_with(422, "from and to: version numbers"));
        };
        let changes = super::dashboards::diff(call.user.id, call.id("dashboard_id")?, from, to).await?;
        Ok(json!({ "changes": to_json(changes)? }))
    })
}

fn run_dashboard_store(call: Call) -> CommandFuture {
    Box::pin(async move {
        to_json(super::dashboards::store(call.user.id, call.id("space_id")?, &spec_of(&call), &origin_of(&call)).await?)
    })
}

fn run_dashboard_save(call: Call) -> CommandFuture {
    Box::pin(async move {
        let base = version_of(&call, "base")?;
        let id = call.id("dashboard_id")?;
        to_json(super::dashboards::save(call.user.id, id, &spec_of(&call), &origin_of(&call), base).await?)
    })
}

fn run_restore(call: Call) -> CommandFuture {
    Box::pin(async move {
        let Some(version) = version_of(&call, "version")? else {
            return Err(laravel::abort_with(422, "version: a version number from 1"));
        };
        to_json(super::dashboards::restore(call.user.id, call.id("dashboard_id")?, version).await?)
    })
}

// LLM providers (#415) -------------------------------------------------------

fn provider_name_property() -> Value {
    json!({ "type": "string", "pattern": "^[a-z][a-z0-9-]{1,23}$", "description": "Provider name, such as intern" })
}

fn provider_save_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": provider_name_property(),
            "base_url": { "type": "string", "description": "OpenAI-compatible base URL, such as https://llm.example.org/v1" },
            "models": { "type": "array", "minItems": 1, "maxItems": 20, "items": { "type": "string" } },
            "default_model": { "type": "string" },
            "key_file": { "type": "string", "description": "Absolute path of the file on the server that holds the API key; the key itself is never sent here" },
            "daily_tokens_per_person": { "type": "integer", "minimum": 1 },
            "monthly_tokens": { "type": "integer", "minimum": 1 },
            "is_default": { "type": "boolean" },
        },
        "required": ["name", "base_url", "models", "default_model", "key_file", "daily_tokens_per_person", "monthly_tokens"],
        "additionalProperties": false,
    })
}

fn provider_test_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "name": provider_name_property() },
        "required": ["name"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.llm.providers.index", method: Method::Get, path: "/api/bi/llm/providers",
        status: 200,
        description: "Lists the LLM providers of the BI chat: OpenAI-compatible base URL, models, default model, \
            budgets, whether the key file is readable, the connection llm-<name> and the class it is cleared for, \
            and the tokens used this month. Never the key. Needs bi_platform.llm.manage on the root.",
        input_schema: no_input, run: run_providers,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.llm.providers.index", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.llm.providers.index", reason: "provider configuration and token sums, no account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.llm.providers.save", method: Method::Put, path: "/api/bi/llm/providers/{name}",
        status: 200,
        description: "Creates or replaces an LLM provider: an OpenAI-compatible endpoint (https, http only inside \
            the own network), its models and default model, the path of the file holding its API key, a token \
            budget per person and day and per month. A new provider's connection starts cleared for V1. Needs \
            bi_platform.llm.manage on the root.",
        input_schema: provider_save_schema, run: run_provider_save,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.llm.providers.save", space: SpaceOf::Object(no_space_of_provider) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.llm.providers.test", method: Method::Post, path: "/api/bi/llm/providers/{name}/test",
        status: 200,
        description: "Sends a short test request to an LLM provider with its default model and answers the start \
            of the reply, the tokens and the time taken; counts against the caller's budget. Needs \
            bi_platform.llm.manage on the root.",
        input_schema: provider_test_schema, run: run_provider_test,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.llm.providers.test", space: SpaceOf::Object(no_space_of_provider) } }

/// Providers live in no space; only the admin may address one, so the
/// refusal comes before anything about the provider is told.
fn no_space_of_provider(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        super::llm::require_manage(call.user.id).await?;
        Ok(None)
    })
}

fn run_providers(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "providers": to_json(super::llm::index(call.user.id).await?)? })) })
}

fn run_provider_save(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ulb_bundle_bi_platform::llm::ProviderInput = call.input()?;
        to_json(super::llm::save(call.user.id, &input).await?)
    })
}

fn run_provider_test(call: Call) -> CommandFuture {
    Box::pin(async move {
        let name = call
            .input
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        to_json(super::llm::test(call.user.id, &name).await?)
    })
}

// Chat (#416) ----------------------------------------------------------------

fn chat_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "question": { "type": "string", "minLength": 1, "maxLength": 2000 },
            "provider": { "type": "string", "description": "A provider of bi_platform.llm.providers; default the admin's default" },
            "model": { "type": "string", "description": "A model of the provider; default its default model" },
            "history": {
                "type": "array", "maxItems": 20,
                "items": {
                    "type": "object",
                    "properties": {
                        "role": { "type": "string", "enum": ["user", "assistant"] },
                        "content": { "type": "string", "maxLength": 20000 }
                    },
                    "required": ["role", "content"],
                    "additionalProperties": false
                },
                "description": "The earlier texts of this conversation, oldest first, at most 40000 characters together"
            }
        },
        "required": ["question"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.chat.ask", method: Method::Post, path: "/api/bi/chat", status: 200,
        description: "Asks the BI chat: the configured LLM answers by calling the tools models, describe, query and \
            propose with the caller's own rights and proposes a dashboard spec, which only the caller saves \
            (bi_platform.dashboards.store). Rows go to the provider only up to its cleared class. Answers the \
            text, the proposed spec or the validator's errors, the tools called and the tokens.",
        input_schema: chat_schema, run: run_chat,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.chat.ask", space: SpaceOf::Instance } }

inventory::submit! {
    Command {
        bundle: KEY, name: "bi_platform.chat.turns", method: Method::Get, path: "/api/bi/chat/turns", status: 200,
        description: "Lists the caller's own last 50 chat questions with provider, model, tools called, whether a \
            spec was proposed and the tokens.",
        input_schema: no_input, run: run_turns,
    }
}
inventory::submit! { CommandSpace { command: "bi_platform.chat.turns", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "bi_platform.chat.turns", reason: "only the caller's own questions, no other account" }
}

#[derive(Debug, Deserialize)]
struct ChatInput {
    question: String,
    provider: Option<String>,
    model: Option<String>,
    #[serde(default)]
    history: Vec<HistoryEntry>,
}

#[derive(Debug, Deserialize)]
struct HistoryEntry {
    role: String,
    content: String,
}

fn run_chat(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ChatInput = call.input()?;
        let history: Vec<(String, String)> = input
            .history
            .into_iter()
            .map(|entry| (entry.role, entry.content))
            .collect();
        let history = ulb_bundle_bi_platform::llm::check_question(&input.question, &history)
            .map_err(|error| laravel::abort_with(422, error))?;
        let question = super::chat::Question {
            text: input.question,
            provider: input.provider,
            model: input.model,
            history,
        };
        to_json(super::chat::ask(&call.user, &question).await?)
    })
}

fn run_turns(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "turns": to_json(super::chat_audit::own(call.user.id).await?)? })) })
}
