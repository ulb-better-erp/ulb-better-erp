//! The agent's append-only event log `ai_agent_turns` (CHT-09.7): every
//! turn, tool call, proposal, confirmation and rejection. The database
//! refuses UPDATE, DELETE and TRUNCATE on it (migration of #823).

use serde_json::Value;

/// Appends one event of `kind` by `user_id` with `detail`.
///
/// # Errors
///
/// A database error.
pub async fn record(user_id: u64, kind: &str, detail: Value) -> laravel::Result<()> {
    let detail = detail.to_string();
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO ai_agent_turns (user_id, kind, detail, tokens, created_at)
         VALUES ({user_id}, {kind}, CAST({detail} AS jsonb), 0, {now})"
    )
    .statement()
    .await?;
    Ok(())
}
