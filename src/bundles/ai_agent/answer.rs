//! The agent answers a mention (#825, slice 4a, CHT-09.1, CHT-09.3,
//! CHT-09.7, `okf/architecture/ai-agent.md` "Answering"). A person's message
//! that mentions the agent queues the job `ai_agent.answer`; the job runs as
//! that person: their tools, the last 20 entries of the same place as data,
//! the shared tool loop, the clearance gate for every result, tokens
//! recorded per reply and per tool call. The answer is an agent message in
//! the same place, published live. Every failure is one plain message and
//! one `turn.failed` row; nothing is retried.
//!
//! The answer is read by everyone in the space (#994,
//! `ulb_bundle_ai_agent::audience`): only the asker's entries are framed as
//! the question, tools are offered only while the context holds no text of
//! anyone else, then only for this space and for one round (a result may
//! hold other people's text), and a result goes in full only up to the
//! class of a chat message.

use laravel::model::create;
use laravel::queue::{Queueable, job};
use serde_json::{Map, Value, json};
use ulb_bundle_ai_agent::audience::{
    Audience, SPACE_CLASS, Speaker, Tools, after_results, audience_of, ceiling, frame_of, keeps, speaker, system_text,
    tools_for,
};
use ulb_bundle_ai_agent::rules::{Disclosure, answers, disclosure};
use ulb_bundle_chat::rules::{MAX_BODY_CHARS, hide_authors};
use ulb_core::InformationClass;
use ulb_core::agent::{Action, Loop, Reply, StopReason, tool_output_frame};
use ulb_core::zone::data_access::may_transfer;

use super::provider::{self, Request, Role, Turn};
use super::tools::{self, Outcome};
use super::{audit, settings, usage};
use crate::bundles::chat::{self, AfterMessage, ChatMessage, live, message_of};
use crate::models::User;
use crate::outbox::connections::answers::service_of;
use crate::outbox::connections::cleared;
use crate::registry::{all_switches, depends_on};
use crate::spaces::find_visible;
use crate::zones::ZONE;

/// The queued job's name.
pub const ANSWER_JOB: &str = "ai_agent.answer";
/// Said when no provider is installed.
pub const NOT_REACHABLE: &str = "Ich bin gerade nicht erreichbar.";
/// Said when the person's tokens of the day are used up.
pub const BUDGET_USED_UP: &str = "Dein Tageslimit an Tokens ist aufgebraucht.";
/// Said when the provider failed or the request needed too many steps.
pub const FAILED: &str = "Das hat leider nicht geklappt.";
/// What the model hears about a writing command: it only proposes.
pub const PROPOSED_NOTE: &str = "Vorgeschlagen: Der Befehl läuft erst, wenn eine berechtigte Person ihn bestätigt.";
/// What the model hears when the asker already has too many proposals waiting.
pub const TOO_MANY_PROPOSALS: &str = "Fehler 429.";
/// What the model hears about a tool that is not offered.
const UNKNOWN_NOTE: &str = "Dieses Werkzeug gibt es nicht.";
/// What the model hears about a call after a round of results in a space.
pub const AFTER_RESULTS_NOTE: &str =
    "Nach einem Ergebnis gibt es im Raum kein weiteres Werkzeug. Verweise auf das private Gespräch.";
/// What the model hears about a call that leaves the space of the chat.
pub const ELSEWHERE_NOTE: &str =
    "Das geht hier nicht: Die Antwort lesen alle im Raum. Verweise auf das private Gespräch.";
/// Entries of the same place the model gets as context.
const CONTEXT_ENTRIES: u64 = 20;
/// Tokens every tool call costs.
pub const TOOL_CALL_TOKENS: u64 = 500;

inventory::submit! {
    crate::outbox::connections::ScheduledFlow { job: "ai_agent.answer", connection: crate::outbox::Connection::Internal }
}

/// The job: answers the mention in the message `message_id`.
#[derive(Debug, Queueable)]
pub struct AnswerMention {
    /// The stored message that mentions the agent.
    pub message_id: u64,
}

#[job(name = "ai_agent.answer", timeout = 4.minutes())]
impl AnswerMention {
    async fn handle(self) -> laravel::Result<()> {
        run(self.message_id).await
    }
}

inventory::submit! { AfterMessage { run: queue_if_mentioned } }

fn queue_if_mentioned(message: &ChatMessage) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
    Box::pin(async move {
        let Ok(settings) = settings::load().await else { return };
        if !answers(settings.enabled, &settings.name, &message.body, message.agent)
            || !switched_on(message.space_id).await
        {
            return;
        }
        if let Err(error) = (AnswerMention { message_id: message.id }).dispatch().await {
            tracing::warn!(%error, message = message.id, "ai agent: queueing the answer failed");
        }
    })
}

/// Whether the agent's bundle (and the chat it needs) is on for the space;
/// a database error counts as off.
async fn switched_on(space_id: u64) -> bool {
    match all_switches().await {
        Ok(switches) => ulb_core::registry::is_on(super::KEY, Some(space_id), &switches, &depends_on),
        Err(_) => false,
    }
}

/// Why a request ends without an answer.
pub(super) enum Failure {
    NotReachable,
    BudgetUsedUp,
    Failed(&'static str),
}

/// Answers the mention in `message_id`, once. Ends quietly (and posts
/// nothing) for a message that is gone, not a person's, no mention, not
/// readable by its author any more, or already handled.
///
/// # Errors
///
/// A database error.
pub async fn run(message_id: u64) -> laravel::Result<()> {
    let Some(row) = ChatMessage::find(message_id).await? else {
        return Ok(());
    };
    let Some(author_id) = row.author_id.filter(|_| !row.agent) else {
        return Ok(());
    };
    let settings = settings::load().await?;
    if !answers(settings.enabled, &settings.name, &row.body, row.agent) || !switched_on(row.space_id).await {
        return Ok(());
    }
    let Some(asker) = User::find(author_id).await? else {
        return Ok(());
    };
    if asker.disabled_at.is_some() {
        return Ok(());
    }
    if !readable_for_a_model(asker.id, row.space_id, row.thread.as_deref()).await? {
        return Ok(());
    }
    if !claim(asker.id, message_id).await? {
        return Ok(());
    }
    let result = match context(&row, asker.id).await {
        Ok((turns, audience)) => turn(&asker, turns, &settings, audience).await,
        Err(_) => Err(Failure::Failed("database")),
    };
    let (text, outcome) = said(result);
    let kind = if outcome.is_ok() {
        "turn.answered"
    } else {
        "turn.failed"
    };
    let reason = outcome.err().unwrap_or("answered");
    audit::record(asker.id, kind, json!({ "message": message_id, "outcome": reason })).await?;
    post(&row, &asker, &settings.name, &text).await
}

/// What the agent says for the result of a turn, and the outcome to log.
pub(super) fn said(result: Result<String, Failure>) -> (String, Result<(), &'static str>) {
    match result {
        Ok(text) => (text, Ok(())),
        Err(Failure::NotReachable) => (NOT_REACHABLE.to_owned(), Err("not_reachable")),
        Err(Failure::BudgetUsedUp) => (BUDGET_USED_UP.to_owned(), Err("budget")),
        Err(Failure::Failed(reason)) => (FAILED.to_owned(), Err(reason)),
    }
}

/// Claims the message for this run: exactly one run gets `true`, however
/// often or in parallel the job runs (unique index on the claim row).
async fn claim(user_id: u64, message_id: u64) -> laravel::Result<bool> {
    let detail = json!({ "message": message_id }).to_string();
    let now = laravel::now().timestamp();
    let claimed: Option<i64> = laravel::db::query!(
        "INSERT INTO ai_agent_turns (user_id, kind, detail, tokens, created_at)
         VALUES ({user_id}, 'turn.claimed', CAST({detail} AS jsonb), 0, {now})
         ON CONFLICT DO NOTHING RETURNING id"
    )
    .scalar()
    .await?;
    Ok(claimed.is_some())
}

async fn post(row: &ChatMessage, asker: &User, name: &str, text: &str) -> laravel::Result<()> {
    let body: String = text
        .trim()
        .chars()
        .filter(|c| *c != '\0')
        .take(MAX_BODY_CHARS)
        .collect();
    let stored = create!(ChatMessage {
        space_id: row.space_id,
        author_id: None::<u64>,
        thread: row.thread.clone(),
        body: body,
        agent: true,
        on_behalf_of: Some(asker.id)
    })
    .await?;
    live::publish(row.space_id, message_of(stored, name.to_owned())).await;
    Ok(())
}

/// Whether the place of the mention may go to a model at all: the asker
/// sees the space, and neither the space nor the artifact of the thread is
/// flagged as possibly V4 or above the class of a chat message a provider
/// may get (V2). Asked as for a model, so a reviewer, who reads
/// a flagged place, gets no answer there either (#1073).
///
/// # Errors
///
/// A database error.
pub async fn readable_for_a_model(asker: u64, space_id: u64, thread: Option<&str>) -> laravel::Result<bool> {
    let door = crate::references::classes::behind_door(SPACE_CLASS, async {
        if find_visible(asker, space_id).await?.is_none() {
            return Ok(false);
        }
        let Some(thread) = thread else {
            return Ok(true);
        };
        let Ok(artifact) = ulb_bundle_chat::rules::check_thread(thread) else {
            return Ok(false);
        };
        Ok(crate::references::resolve_one(asker, &artifact).await?.is_some())
    });
    crate::v4_flags::through_model(door).await
}

/// The context: the last entries of the same place, up to the asked
/// message, as the asker may read them: a person's entry framed, the
/// asker's own as the question and everyone else's as chat, the agent's
/// as its own words. With them the audience:
/// the space, and whether anyone but the asker steered an entry.
async fn context(row: &ChatMessage, asker: u64) -> laravel::Result<(Vec<Turn>, Audience)> {
    let mut query = ChatMessage::query().filter(ChatMessage::space_id.eq(row.space_id) & ChatMessage::id.le(row.id));
    query = match &row.thread {
        Some(artifact) => query.filter(ChatMessage::thread.eq(artifact.as_str())),
        None => query.filter(ChatMessage::thread.is_null()),
    };
    let mut rows = query
        .order_by(ChatMessage::id.desc())
        .limit(CONTEXT_ENTRIES)
        .get()
        .await?;
    rows.reverse();
    let speakers: Vec<Speaker> = rows
        .iter()
        .map(|entry| speaker(asker, entry.author_id, entry.agent))
        .collect();
    let audience = audience_of(row.space_id, &speakers);
    let mut messages = chat::messages(rows).await?;
    // The answer is read by everyone in the space, also by those who may
    // not see the persons of the team (RCH-02): no name goes to the model.
    hide_authors(messages.iter_mut(), 0, false);
    debug_assert_eq!(messages.len(), speakers.len(), "one view per row");
    let turns = messages
        .into_iter()
        .zip(speakers)
        .filter(|(_, speaker)| keeps(audience, *speaker))
        .map(|(message, speaker)| {
            if message.agent {
                return Turn::new(Role::Assistant, message.body);
            }
            Turn::new(Role::User, tool_output_frame(frame_of(speaker), &message.body))
        })
        .collect();
    Ok((turns, audience))
}

/// The BI platform's provider named in the settings, asked for `asker`;
/// not reachable when it is not configured (also when the settings name none).
async fn configured(
    asker: &User,
    settings: &ulb_bundle_ai_agent::settings::Settings,
) -> Result<std::sync::Arc<dyn provider::Provider>, Failure> {
    if crate::bundles::bi_platform::llm::provider(Some(&settings.provider))
        .await
        .is_err()
    {
        return Err(Failure::NotReachable);
    }
    Ok(std::sync::Arc::new(super::llm::Llm::new(
        asker.id,
        settings.provider.clone(),
    )))
}

/// The model's answer for `asker` to the conversation `turns`, read by
/// `audience`: the loop with tools, clearance gate and budget (shared by a
/// mention and the private conversation).
pub(super) async fn turn(
    asker: &User,
    turns: Vec<Turn>,
    settings: &ulb_bundle_ai_agent::settings::Settings,
    audience: Audience,
) -> Result<String, Failure> {
    let failed = |_: laravel::Error| Failure::Failed("database");
    let provider = match provider::current() {
        Some(installed) => installed,
        None => configured(asker, settings).await?,
    };
    let left = usage::left(asker.id).await.map_err(failed)?;
    if left == 0 {
        return Err(Failure::BudgetUsedUp);
    }
    let mut offer = tools_for(audience);
    let tools = tools::tools_in(asker, offer).await.map_err(failed)?;
    let mut turns = turns;
    let cleared_for = cleared(&format!("llm-{}", settings.provider))
        .await
        .unwrap_or(InformationClass::V1);
    // The chat and the instructions are V2 data themselves: a provider that
    // is not cleared for V2 gets nothing (the start clearance of an `llm-`
    // connection is V1).
    if !may_transfer(ZONE, InformationClass::V2, cleared_for) {
        return Err(Failure::Failed("clearance"));
    }
    let mut agent_loop = Loop::new(tools.iter().map(|tool| tool.name.to_owned()), left);
    loop {
        if usage::left(asker.id).await.map_err(failed)? == 0 {
            return Err(Failure::BudgetUsedUp);
        }
        let request = Request {
            model: settings.model.clone(),
            instructions: system_text(offer, &settings.instructions),
            turns: turns.clone(),
            tools: tools.clone(),
        };
        let reply = provider
            .complete(request)
            .await
            .map_err(|_| Failure::Failed("provider"))?;
        let used = match &reply {
            Reply::Text { usage, .. } | Reply::Tools { usage, .. } => usage.total(),
        };
        usage::record(asker.id, used).await.map_err(failed)?;
        let calls = match &reply {
            Reply::Tools { calls, .. } => calls.clone(),
            Reply::Text { .. } => Vec::new(),
        };
        match agent_loop.on_reply(reply) {
            Action::Answer(text) if !text.trim().is_empty() => return Ok(text),
            Action::Answer(_) => return Err(Failure::Failed("empty")),
            Action::Stop(StopReason::TokenBudget) => return Err(Failure::BudgetUsedUp),
            Action::Stop(StopReason::StepLimit) => return Err(Failure::Failed("steps")),
            Action::RunTools { .. } => {}
        }
        let mut asked = Turn::new(Role::Assistant, String::new());
        asked.calls.clone_from(&calls);
        turns.push(asked);
        let (mut refused, mut late) = (0_u64, 0_u64);
        for call in calls {
            if !tools.iter().any(|tool| tool.name == call.name) {
                refused += 1;
                turns.push(Turn::new(Role::ToolOutput, tool_output_frame(&call.name, UNKNOWN_NOTE)));
                continue;
            }
            // The tools stay in the request (a provider may refuse tool
            // history without them); after a round of results in a space a
            // call is answered here and never runs.
            if let Tools::None = offer {
                late += 1;
                turns.push(Turn::new(
                    Role::ToolOutput,
                    tool_output_frame(&call.name, AFTER_RESULTS_NOTE),
                ));
                continue;
            }
            let full_up_to = ceiling(audience, cleared_for);
            let (text, charged) = run_tool(asker, &call.name, call.arguments, full_up_to, offer).await;
            if charged {
                usage::record(asker.id, TOOL_CALL_TOKENS).await.map_err(failed)?;
            }
            turns.push(Turn::new(Role::ToolOutput, tool_output_frame(&call.name, &text)));
        }
        offer = after_results(offer);
        if late > 0 {
            audit::record(
                asker.id,
                "tool.refused",
                json!({ "outcome": "after_results", "count": late }),
            )
            .await
            .map_err(failed)?;
        }
        if refused > 0 {
            audit::record(
                asker.id,
                "tool.refused",
                json!({ "outcome": "unknown_tool", "count": refused }),
            )
            .await
            .map_err(failed)?;
        }
    }
}

/// One tool call as the model hears of it, and whether it costs tokens.
async fn run_tool(
    asker: &User,
    name: &str,
    arguments: Value,
    cleared_for: InformationClass,
    offer: Tools,
) -> (String, bool) {
    let input = arguments.as_object().cloned().unwrap_or_default();
    match tools::call_in(asker.clone(), name, arguments, offer).await {
        Ok(Outcome::Result(value)) => {
            let class = class_of(name, &input).await;
            let full = disclosure(cleared_for, class) == Disclosure::Full && may_transfer(ZONE, class, cleared_for);
            let shown = if full { value } else { summary(&value) };
            (shown.to_string(), true)
        }
        Ok(Outcome::Proposal { command, input }) => {
            let space = match offer {
                Tools::OfSpace(space) => Some(space),
                Tools::All | Tools::None => None,
            };
            match super::proposals::store(asker.id, command, &input, space).await {
                Ok(Some(_)) => (PROPOSED_NOTE.to_owned(), true),
                Ok(None) => (TOO_MANY_PROPOSALS.to_owned(), true),
                Err(_) => ("Interner Fehler.".to_owned(), true),
            }
        }
        Ok(Outcome::Error { status, .. }) => (format!("Fehler {status}."), true),
        Ok(Outcome::UnknownTool) => (UNKNOWN_NOTE.to_owned(), false),
        Ok(Outcome::Elsewhere) => (ELSEWHERE_NOTE.to_owned(), true),
        Err(_) => ("Interner Fehler.".to_owned(), true),
    }
}

/// The class of a read's answer: the class of its service, V2 when the
/// command names none, V4 when the class cannot be read.
async fn class_of(name: &str, input: &Map<String, Value>) -> InformationClass {
    match service_of(name, input) {
        Some(reference) => crate::bundles::software_catalog::data_class::data_class(&reference)
            .await
            .unwrap_or(InformationClass::V4),
        None => InformationClass::V2,
    }
}

/// Counts and field names of `value`, no values: what the model gets above
/// the provider's clearance.
fn summary(value: &Value) -> Value {
    match value {
        Value::Array(items) => json!({ "count": items.len(), "fields": fields_of(items.first()) }),
        Value::Object(map) => {
            let counts: Map<String, Value> = map
                .iter()
                .filter_map(|(key, value)| value.as_array().map(|items| (key.clone(), json!(items.len()))))
                .collect();
            let (named, other): (Vec<&String>, Vec<&String>) = map.keys().partition(|key| is_field_name(key));
            json!({ "fields": named, "other_fields": other.len(), "counts": counts })
        }
        _ => json!({ "fields": [] }),
    }
}

fn fields_of(first: Option<&Value>) -> Vec<&String> {
    first
        .and_then(Value::as_object)
        .map(|map| map.keys().filter(|key| is_field_name(key)).collect())
        .unwrap_or_default()
}

/// Whether `key` looks like a field name (`snake_case` identifier) and not
/// like data used as a key (a name, an id, a date).
fn is_field_name(key: &str) -> bool {
    (1..=40).contains(&key.len())
        && key.starts_with(|c: char| c.is_ascii_lowercase())
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
