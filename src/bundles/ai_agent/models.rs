//! The stored rows of the bundle `ai-agent` (#823). Models only: the rules
//! are in `ulb_bundle_ai_agent`.

use laravel::db::Json;
use laravel::model::model;
use laravel::time::Timestamp;

/// The admin's configuration of the agent: one row, id 1.
#[model(table = "ai_agent_settings")]
pub struct AgentSettings {
    pub id: u64,
    pub name: String,
    pub enabled: bool,
    pub provider: String,
    pub model: String,
    pub instructions: String,
    pub allow_list: Json<Vec<String>>,
    pub daily_tokens: i64,
    pub updated_by: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One message of a person's private conversation with the agent (#855):
/// theirs, or the agent's answer to it. Only the owner reads it.
#[model(table = "ai_agent_messages")]
pub struct AgentMessage {
    pub id: u64,
    pub user_id: u64,
    pub from_agent: bool,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// A writing tool call of the agent, stored as a card (#826): the asker,
/// the command, the arguments as the model sent them, and its state.
/// Whoever sees the space (or only the asker, in the private conversation)
/// reads it; a person who may run the command confirms it.
#[model(table = "ai_agent_proposals")]
pub struct AgentProposal {
    pub id: u64,
    pub user_id: u64,
    pub space_id: Option<u64>,
    pub command: String,
    pub input: Json<serde_json::Value>,
    pub state: String,
    pub decided_by: Option<u64>,
    pub decided_at: Option<Timestamp>,
    pub status: Option<i32>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
