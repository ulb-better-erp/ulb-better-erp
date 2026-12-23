//! The audit of the BI chat (#416, BI-15): one append-only row per
//! question with provider, model, the tools called and their statuses,
//! whether a spec was proposed, and the tokens. The person's own turns are
//! listed back to them only (`bi_platform.chat.turns`).

use serde::Serialize;

use super::chat::Turn;

/// A turn as its author sees it in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TurnView {
    pub id: u64,
    pub question: String,
    pub provider: String,
    pub model: String,
    pub tools: Vec<String>,
    pub proposed: bool,
    pub tokens: u64,
    /// Why the chat stopped early (`steps`, `tokens`, `repairs`, `error`);
    /// empty when the model answered.
    pub stopped: String,
    /// The class of the answer: the highest class the model was given
    /// (CLS-03.11); empty for turns before it was kept.
    pub class: String,
    /// RFC 3339.
    pub created_at: String,
}

/// Stores the audit row of `turn`.
///
/// # Errors
///
/// A database error.
pub async fn record(user_id: u64, question: &str, turn: &Turn) -> laravel::Result<()> {
    let calls = serde_json::to_string(&turn.tool_calls).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let now = laravel::now().timestamp();
    let tokens = i64::try_from(turn.tokens).unwrap_or(i64::MAX);
    let steps = i64::try_from(turn.steps).unwrap_or(i64::MAX);
    let proposed = turn.proposal.is_some();
    let (provider, model) = (&turn.provider, &turn.model);
    let stopped = turn.stopped.unwrap_or("");
    let class = turn.class.label();
    laravel::db::query!(
        "INSERT INTO bi_chat_turns (user_id, question, provider, model, tool_calls, proposed, steps, tokens, stopped, class, created_at)
         VALUES ({user_id}, {question}, {provider}, {model}, CAST({calls} AS jsonb), {proposed}, {steps}, {tokens}, {stopped}, {class}, {now})"
    )
    .statement()
    .await?;
    Ok(())
}

/// id, question, provider, model, tool calls, proposed, tokens, stopped,
/// class, created at.
type TurnRow = (
    i64,
    String,
    String,
    String,
    serde_json::Value,
    bool,
    i64,
    String,
    String,
    laravel::time::Timestamp,
);

/// The last 50 turns of `user_id`, newest first.
///
/// # Errors
///
/// A database error.
pub async fn own(user_id: u64) -> laravel::Result<Vec<TurnView>> {
    let rows: Vec<TurnRow> = laravel::db::query!(
        "SELECT id, question, provider, model, tool_calls, proposed, tokens, stopped, COALESCE(class, ''), created_at FROM bi_chat_turns
          WHERE user_id = {user_id} ORDER BY id DESC LIMIT 50"
    )
    .select_as()
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, question, provider, model, calls, proposed, tokens, stopped, class, created_at)| TurnView {
                id: id.unsigned_abs(),
                question,
                provider,
                model,
                tools: calls
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|call| call["tool"].as_str().map(str::to_owned))
                    .collect(),
                proposed,
                tokens: tokens.unsigned_abs(),
                stopped,
                class,
                created_at: created_at.to_string(),
            },
        )
        .collect())
}
