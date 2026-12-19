//! Bundle `ai-agent` (#85, CHT-09, #760): the configured agent in the chat
//! (`okf/architecture/ai-agent.md`). The pure rules and the shared tool loop
//! are in `ulb_bundle_ai_agent` and `ulb_core::agent`; this module is the
//! Laravel glue. Slice 1 registers the bundle and one command that reports the
//! agent's state: switched off until the admin configures it (CHT-09.5, next
//! slice); tables, tools and the chat connection follow.

use serde_json::{Value, json};

use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::registry::{BundleEntry, Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf};

/// The bundle's key.
pub const KEY: &str = "ai-agent";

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

fn run_status(_: Call) -> CommandFuture {
    Box::pin(async { Ok(json!({ "enabled": false, "name": null, "tools": [] })) })
}

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &[],
        description: "No rows yet: the agent is switched off until an admin configures it (CHT-09.5)",
        seed: seed_nothing,
    }
}

fn seed_nothing(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async { Ok(()) })
}
