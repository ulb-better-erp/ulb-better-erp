//! The private conversation with the agent (#855, slice 4c, CHT-09.2,
//! `okf/architecture/ai-agent-answering.md` "Private conversation"). Each
//! person has one conversation, rows of `ai_agent_messages` that only they
//! read or write: the commands take the person from the call, never from
//! the input. A message queues the job `ai_agent.answer_private`, which is
//! the answer flow of a mention with another context: the last 20 rows of
//! this conversation, nothing of any space.

use laravel::event::Event;
use laravel::model::create;
use laravel::prelude::*;
use laravel::queue::{Queueable, job};
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_ai_agent::audience::{ASKER_FRAME, Audience};
use ulb_bundle_chat::rules::{self, MAX_BODY_CHARS, check_body};
use ulb_core::agent::tool_output_frame;

use super::answer::{said, turn};
use super::provider::{Role, Turn};
use super::{AgentMessage, KEY, audit, settings};
use crate::models::User;
use crate::registry::{
    Call, Command, CommandFuture, CommandSpace, Method, ShowsNoPersons, SpaceOf, all_switches, depends_on, to_json,
};

/// Most messages a person may store per day (`429` above).
pub const MAX_PER_DAY: i64 = 200;
/// Entries of the conversation the model gets as context.
const CONTEXT_ENTRIES: u64 = 20;
/// Most messages of one page.
const MAX_PAGE: usize = 200;

inventory::submit! {
    crate::outbox::connections::ScheduledFlow {
        job: "ai_agent.answer_private", connection: crate::outbox::Connection::Internal,
    }
}

/// The private channel of a person's conversation.
#[must_use]
pub fn channel_of(user_id: u64) -> String {
    format!("users.{user_id}.agent")
}

/// A message of the conversation, as the person sees it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct MessageView {
    pub id: u64,
    pub from_agent: bool,
    pub body: String,
    pub at: String,
}

fn view_of(row: AgentMessage) -> MessageView {
    MessageView {
        id: row.id,
        from_agent: row.from_agent,
        body: row.body,
        at: row.created_at.to_string(),
    }
}

/// A message was added to a conversation; the payload is the message as
/// `ai_agent.conversation.show` shows it.
#[derive(Debug, Event)]
#[event(broadcast(name = "agent.message", private = "users.{user_id}.agent", immediately))]
pub struct AgentMessagePosted {
    pub(crate) user_id: u64,
    pub id: u64,
    pub from_agent: bool,
    pub body: String,
    pub at: String,
}

async fn publish(user_id: u64, message: MessageView) {
    let event = AgentMessagePosted {
        user_id,
        id: message.id,
        from_agent: message.from_agent,
        body: message.body,
        at: message.at,
    };
    if let Err(error) = event.dispatch().await {
        tracing::warn!(%error, user_id, "ai agent: publishing a private message failed");
    }
}

/// The channel check of `users.{user_id}.agent`: only the owner.
///
/// # Errors
///
/// Never.
pub async fn channel(Authenticated(user): Authenticated<User>, Params(user_id): Params<u64>) -> laravel::Result<bool> {
    Ok(may_listen(&user, user_id))
}

/// Whether `user` may subscribe to the conversation channel of `owner`.
#[must_use]
pub const fn may_listen(user: &User, owner: u64) -> bool {
    user.id == owner
}

/// The job: answers the message `message_id` of a private conversation.
#[derive(Debug, Queueable)]
pub struct AnswerPrivate {
    /// The stored message of the person.
    pub message_id: u64,
}

#[job(name = "ai_agent.answer_private", timeout = 4.minutes())]
impl AnswerPrivate {
    async fn handle(self) -> laravel::Result<()> {
        run(self.message_id).await
    }
}

async fn switched_on() -> bool {
    match all_switches().await {
        Ok(switches) => ulb_core::registry::is_on(KEY, None, &switches, &depends_on),
        Err(_) => false,
    }
}

async fn stored_today(user_id: u64) -> laravel::Result<i64> {
    let since = laravel::now().timestamp().as_second() - 86_400;
    let count: Option<i64> = laravel::db::query!(
        "SELECT COUNT(*) FROM ai_agent_messages
         WHERE user_id = {user_id} AND from_agent = false AND EXTRACT(EPOCH FROM created_at)::bigint > {since}"
    )
    .scalar()
    .await?;
    Ok(count.unwrap_or(0))
}

/// Stores the person's message and queues the answer.
///
/// # Errors
///
/// `404` when the bundle is off, `422` for an empty or too long text, `429`
/// above [`MAX_PER_DAY`]; a database error.
pub async fn send(user: &User, text: &str) -> laravel::Result<MessageView> {
    if !switched_on().await {
        return Err(laravel::abort_with(404, "not found"));
    }
    let body = check_body(text).map_err(|error| laravel::abort_with(422, error.to_string()))?;
    if stored_today(user.id).await? >= MAX_PER_DAY {
        return Err(laravel::abort_with(429, "Zu viele Nachrichten an den Agenten heute."));
    }
    let row = create!(AgentMessage {
        user_id: user.id,
        from_agent: false,
        body: body
    })
    .await?;
    let id = row.id;
    let message = view_of(row);
    publish(user.id, message.clone()).await;
    if let Err(error) = (AnswerPrivate { message_id: id }).dispatch().await {
        tracing::warn!(%error, message = id, "ai agent: queueing the private answer failed");
    }
    Ok(message)
}

/// The newest `limit` messages of the person's conversation before the
/// message id `before` (all with `None`), oldest first, and whether older
/// ones exist.
///
/// # Errors
///
/// A database error.
pub async fn show(user_id: u64, limit: Option<usize>, before: Option<u64>) -> laravel::Result<Value> {
    let limit = rules::page_size(limit, MAX_PAGE);
    let mut query = AgentMessage::query().filter(AgentMessage::user_id.eq(user_id));
    if let Some(before) = before {
        query = query.filter(AgentMessage::id.lt(before));
    }
    let mut rows = query
        .order_by(AgentMessage::id.desc())
        .limit(limit as u64 + 1)
        .get()
        .await?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    rows.reverse();
    let messages: Vec<MessageView> = rows.into_iter().map(view_of).collect();
    Ok(json!({ "messages": to_json(messages)?, "more": more }))
}

/// Deletes the person's whole conversation; returns how many rows went.
///
/// # Errors
///
/// A database error.
pub async fn clear(user_id: u64) -> laravel::Result<u64> {
    Ok(
        laravel::db::query!("DELETE FROM ai_agent_messages WHERE user_id = {user_id}")
            .statement()
            .await?
            .rows_affected(),
    )
}

/// The context: the last entries of this person's conversation up to
/// `row`, the agent's own as assistant turns and the rest as framed data.
async fn context(row: &AgentMessage) -> laravel::Result<Vec<Turn>> {
    let mut rows = AgentMessage::query()
        .filter(AgentMessage::user_id.eq(row.user_id) & AgentMessage::id.le(row.id))
        .order_by(AgentMessage::id.desc())
        .limit(CONTEXT_ENTRIES)
        .get()
        .await?;
    rows.reverse();
    Ok(rows
        .into_iter()
        .map(|message| {
            if message.from_agent {
                Turn::new(Role::Assistant, message.body)
            } else {
                Turn::new(Role::User, tool_output_frame(ASKER_FRAME, &message.body))
            }
        })
        .collect())
}

/// Claims the message for this run (one answer per message, however often
/// or in parallel the job runs).
async fn claim(user_id: u64, message_id: u64) -> laravel::Result<bool> {
    let detail = json!({ "private_message": message_id }).to_string();
    let now = laravel::now().timestamp();
    let claimed: Option<i64> = laravel::db::query!(
        "INSERT INTO ai_agent_turns (user_id, kind, detail, tokens, created_at)
         VALUES ({user_id}, 'turn.claimed_private', CAST({detail} AS jsonb), 0, {now})
         ON CONFLICT DO NOTHING RETURNING id"
    )
    .scalar()
    .await?;
    Ok(claimed.is_some())
}

/// Answers the message `message_id` once. Ends quietly for a message that
/// is gone or the agent's own, an agent that is off, a disabled person or a
/// message already handled.
///
/// # Errors
///
/// A database error.
pub async fn run(message_id: u64) -> laravel::Result<()> {
    let Some(row) = AgentMessage::find(message_id).await? else {
        return Ok(());
    };
    if row.from_agent {
        return Ok(());
    }
    let settings = settings::load().await?;
    if !settings.enabled || !switched_on().await {
        return Ok(());
    }
    let Some(asker) = User::find(row.user_id).await? else {
        return Ok(());
    };
    if asker.disabled_at.is_some() || !claim(asker.id, message_id).await? {
        return Ok(());
    }
    let result = match context(&row).await {
        Ok(turns) => turn(&asker, turns, &settings, Audience::AskerAlone).await,
        Err(_) => Err(super::answer::Failure::Failed("database")),
    };
    let (text, outcome) = said(result);
    let kind = if outcome.is_ok() {
        "turn.answered"
    } else {
        "turn.failed"
    };
    let reason = outcome.err().unwrap_or("answered");
    audit::record(
        asker.id,
        kind,
        json!({ "private_message": message_id, "outcome": reason }),
    )
    .await?;
    let body: String = text
        .trim()
        .chars()
        .filter(|c| *c != '\0')
        .take(MAX_BODY_CHARS)
        .collect();
    let stored = create!(AgentMessage {
        user_id: asker.id,
        from_agent: true,
        body: body
    })
    .await?;
    publish(asker.id, view_of(stored)).await;
    Ok(())
}

#[derive(Deserialize)]
struct ShowInput {
    limit: Option<usize>,
    before: Option<u64>,
}

#[derive(Deserialize)]
struct SendInput {
    /// `None` when the REST middleware turned a blank text into null.
    body: Option<String>,
}

fn show_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "limit": { "type": "integer", "minimum": 1, "maximum": 200 },
            "before": { "type": "integer", "minimum": 1, "description": "Message id; shows the ones before it" },
        },
        "additionalProperties": false,
    })
}

fn send_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "body": { "type": "string", "maxLength": 4000 } },
        "required": ["body"],
        "additionalProperties": false,
    })
}

fn no_input() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.conversation.show", method: Method::Get, path: "/api/ai-agent/conversation", status: 200,
        description: "Shows your private conversation with the agent: the newest messages (50 by default), oldest \\
            first, and whether older ones exist. Only you read it.",
        input_schema: show_schema, run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.conversation.show", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons {
        command: "ai_agent.conversation.show",
        reason: "the conversation holds only your own messages and the agent's answers",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.conversation.send", method: Method::Post, path: "/api/ai-agent/conversation", status: 200,
        description: "Writes to the agent in your private conversation; the answer follows as a message of the \\
            conversation. At most 200 messages a day.",
        input_schema: send_schema, run: run_send,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.conversation.send", space: SpaceOf::Instance } }

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.conversation.clear", method: Method::Delete, path: "/api/ai-agent/conversation", status: 200,
        description: "Deletes your whole private conversation with the agent.",
        input_schema: no_input, run: run_clear,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.conversation.clear", space: SpaceOf::Instance } }

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ShowInput = call.input()?;
        show(call.user.id, input.limit, input.before).await
    })
}

fn run_send(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: SendInput = call.input()?;
        let message = send(&call.user, input.body.as_deref().unwrap_or_default()).await?;
        to_json(message)
    })
}

fn run_clear(call: Call) -> CommandFuture {
    Box::pin(async move { Ok(json!({ "deleted": clear(call.user.id).await? })) })
}
