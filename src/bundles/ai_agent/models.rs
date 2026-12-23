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
