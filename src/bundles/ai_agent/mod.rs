//! Bundle `ai-agent` (#85, CHT-09, #760): the configured agent in the chat
//! (`okf/architecture/ai-agent.md`). The pure rules and the shared tool loop
//! are in `ulb_bundle_ai_agent` and `ulb_core::agent`; this module is the
//! Laravel glue. Slice 1 registered the bundle; slice 2 (#823) adds the admin's
//! configuration (CHT-09.5), the append-only log and the daily token limit
//! (CHT-09.7); tools and the chat connection follow.

use laravel::model::create;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_ai_agent::settings::{Settings, SettingsInput};

use crate::identity::demo::{ADMIN, account};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::registry::{
    BundleEntry, Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, to_json,
};
use crate::roles::PermissionEntry;

pub mod answer;
pub mod audit;
pub mod llm;
mod models;
pub mod private;
pub mod proposals;
pub mod provider;
pub mod settings;
pub mod tools;
pub mod usage;

pub use models::{AgentMessage, AgentProposal, AgentSettings};

/// The agent's instructions and allow-list are internal, never public.
impl ulb_core::Classified for AgentSettings {
    const CLASS: ulb_core::InformationClass = ulb_core::InformationClass::V2;
}

impl ulb_core::Classified for AgentMessage {
    const CLASS: ulb_core::InformationClass = ulb_core::InformationClass::V2;
}

impl ulb_core::Classified for AgentProposal {
    const CLASS: ulb_core::InformationClass = ulb_core::InformationClass::V2;
}

/// The bundle's key.
pub const KEY: &str = "ai-agent";

/// The key that lets an account configure the agent (CHT-09.5): only on
/// the root.
pub const MANAGE: &str = "ai_agent.manage";

inventory::submit! {
    PermissionEntry {
        key: MANAGE,
        root_only: true,
        description: "Configure the chat agent: name, provider, model, instructions, allowed tools, tokens per person and day.",
    }
}

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["chat"],
        description: "AI agent in the chat: answers requests, proposes actions a person confirms (CHT-09)",
    }
}

inventory::submit! {
    crate::registry::search::NotSearchable { bundle: KEY, reason: "the agent's answers are chat messages, found through the chat" }
}

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.status", method: Method::Get, path: "/api/ai-agent/status", status: 200,
        description: "Shows whether the chat agent is switched on and what it may use as tools. Until the admin \
            configures it (name, provider, model, allow-list) it is off: it does not answer and has no tools.",
        input_schema: no_input, run: run_status,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.status", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "ai_agent.status", reason: "the state of the agent names no account" }
}

fn run_status(call: Call) -> CommandFuture {
    Box::pin(async move {
        let settings = settings::load().await?;
        let on = settings.enabled;
        Ok(json!({
            "enabled": on,
            "name": on.then_some(settings.name),
            "tokens_left_today": usage::left(call.user.id).await?,
            "tools": tools::tools_for(&call.user).await?.into_iter().map(|tool| tool.name).collect::<Vec<_>>(),
        }))
    })
}

fn settings_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "maxLength": 32, "description": "The name people mention with @" },
            "enabled": { "type": "boolean" },
            "provider": { "type": "string", "maxLength": 64, "description": "Key of the provider connection, empty when none" },
            "model": { "type": "string", "maxLength": 128 },
            "instructions": { "type": "string", "maxLength": 8000 },
            "allow_list": {
                "type": "array", "maxItems": 400, "items": { "type": "string" },
                "description": "Names of the commands the agent may use as tools (at most 200 distinct)"
            },
            "daily_tokens": { "type": "integer", "minimum": 1000, "maximum": 10_000_000, "description": "Tokens per person and day" },
        },
        "required": ["name", "enabled", "provider", "model", "instructions", "allow_list", "daily_tokens"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.settings.show", method: Method::Get, path: "/api/ai-agent/settings", status: 200,
        description: "Shows the agent's configuration: name, provider, model, instructions, allow-list, tokens per \
            person and day. Needs ai_agent.manage on the root. Before the first save: off, default limit.",
        input_schema: no_input, run: run_settings_show,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.settings.show", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons { command: "ai_agent.settings.show", reason: "the configuration names no account" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.settings.update", method: Method::Put, path: "/api/ai-agent/settings", status: 200,
        description: "Saves the agent's configuration (checked: name, provider, model, instructions, allow-list of \
            registered commands, tokens per person and day). Needs ai_agent.manage on the root; every save is logged.",
        input_schema: settings_schema, run: run_settings_update,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.settings.update", space: SpaceOf::Instance } }

fn view(settings: Settings) -> laravel::Result<Value> {
    to_json(settings_json(&settings))
}

fn settings_json(settings: &Settings) -> Value {
    json!({
        "name": settings.name, "enabled": settings.enabled, "provider": settings.provider,
        "model": settings.model, "instructions": settings.instructions,
        "allow_list": settings.allow_list, "daily_tokens": settings.daily_tokens,
    })
}

fn run_settings_show(call: Call) -> CommandFuture {
    Box::pin(async move { view(settings::show(call.user.id).await?) })
}

#[derive(Debug, Deserialize)]
struct UpdateInput {
    name: String,
    enabled: bool,
    provider: String,
    model: String,
    instructions: String,
    allow_list: Vec<String>,
    daily_tokens: u64,
}

fn run_settings_update(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: UpdateInput = call.input()?;
        let saved = settings::save(
            call.user.id,
            &SettingsInput {
                name: input.name,
                enabled: input.enabled,
                provider: input.provider,
                model: input.model,
                instructions: input.instructions,
                allow_list: input.allow_list,
                daily_tokens: input.daily_tokens,
            },
        )
        .await?;
        view(saved)
    })
}

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-org"],
        description: "The agent configured but switched off (no provider yet), with its settings logged, 1,200 tokens charged to the admin and a short private conversation of the admin",
        seed: seed_agent,
    }
}

fn seed_agent(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        if AgentSettings::first_where(AgentSettings::id.eq(1_u64)).await?.is_some() {
            return Ok(());
        }
        let admin = account(ADMIN).await?;
        let demo = ulb_bundle_ai_agent::settings::check(&SettingsInput {
            name: "Bibo".to_owned(),
            enabled: false,
            provider: String::new(),
            model: String::new(),
            instructions: "Antworte knapp und auf Deutsch.".to_owned(),
            allow_list: vec!["ai_agent.status".to_owned()],
            daily_tokens: ulb_bundle_ai_agent::settings::DEFAULT_DAILY_TOKENS,
        })
        .map_err(|error| laravel::abort_with(500, error.to_string()))?;
        laravel::db::transaction(async |_| {
            settings::persist(admin.id, &demo).await?;
            usage::charge(admin.id, 1_200).await?;
            for (from_agent, body) in [
                (false, "Welche Tools darfst du benutzen?"),
                (
                    true,
                    "Noch keine: Ich bin ausgeschaltet, bis ein Provider eingerichtet ist.",
                ),
            ] {
                create!(AgentMessage {
                    user_id: admin.id,
                    from_agent: from_agent,
                    body: body
                })
                .await?;
            }
            // A card waiting in the private conversation (CHT-09.4).
            create!(AgentProposal {
                user_id: admin.id,
                command: "ai_agent.settings.update",
                input: laravel::db::Json(json!({ "name": "Bibo", "enabled": true })),
                state: "pending"
            })
            .await?;
            Ok::<_, laravel::Error>(())
        })
        .await
    })
}
