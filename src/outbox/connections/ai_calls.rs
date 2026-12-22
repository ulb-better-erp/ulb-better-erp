//! The gate and the log of AI calls (CLS-03, #708,
//! `okf/requirements/cls/CLS-03.md`).
//!
//! * A model has the clearance of its connection kind (`llm-<name>`,
//!   CLS-03.1): V1 until two holders of the clearing key raise it.
//! * [`admit`] lets a context go to a model only when the highest class of
//!   what it carries is at most that clearance (CLS-03.2); otherwise the
//!   call is refused before anything is sent.
//! * Every call, sent or refused, leaves one append-only row in `ai_calls`
//!   with the door, the kind, the model, the clearance, the context class
//!   and, when refused, the reason (CLS-03.16, CLS-03.17). Whoever holds
//!   the clearing key on the root reads every row, everyone else their own
//!   (CLS-03.18).

use serde::Serialize;
use serde_json::{Value, json};
use ulb_core::InformationClass;
use ulb_core::registry::CORE;

use crate::registry::{Call, Command, CommandFuture, Method, ShowsNoPersons};

/// The answer to a context above the model's clearance.
pub const NOT_CLEARED: &str = "nicht freigegeben für dieses Modell";

/// Rows a list shows at most.
pub const LISTED: i64 = 200;

/// One call to a model, as the log keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiCall<'a> {
    /// Where the call came from: `bi-chat`, `llm-test`.
    pub door: &'a str,
    /// The connection kind, `llm-<name>`.
    pub kind: &'a str,
    pub model: &'a str,
    pub cleared_up_to: InformationClass,
    /// The highest class of what the call carries.
    pub context: InformationClass,
}

/// `Ok` with the clearance of `kind` when a context of class `context` may
/// go to it; `403` naming the model, the context class and the clearance
/// otherwise. The refusal is logged; nothing is sent.
///
/// # Errors
///
/// `403`; a database error.
pub async fn admit(
    user_id: u64,
    door: &str,
    kind: &str,
    model: &str,
    context: InformationClass,
) -> laravel::Result<InformationClass> {
    let cleared_up_to = super::cleared(kind).await?;
    if context <= cleared_up_to {
        return Ok(cleared_up_to);
    }
    let reason = format!("{NOT_CLEARED}: {model} ({kind}) is cleared up to {cleared_up_to}, the context is {context}");
    let call = AiCall {
        door,
        kind,
        model,
        cleared_up_to,
        context,
    };
    refused(user_id, &call, &reason).await?;
    Err(laravel::abort_with(403, reason))
}

/// Logs `call` as sent.
///
/// # Errors
///
/// A database error.
pub async fn allowed(user_id: u64, call: &AiCall<'_>) -> laravel::Result<()> {
    record(user_id, call, "allowed", "", None).await
}

/// Logs a tool call of MCP client `client_id`: `command` sent, or refused
/// for `refusal`.
///
/// # Errors
///
/// A database error.
pub async fn client_call(
    user_id: u64,
    call: &AiCall<'_>,
    client_id: u64,
    command: &str,
    refusal: Option<&str>,
) -> laravel::Result<()> {
    let outcome = if refusal.is_some() { "refused" } else { "allowed" };
    record(
        user_id,
        call,
        outcome,
        refusal.unwrap_or_default(),
        Some((client_id, command)),
    )
    .await
}

/// Logs `call` as refused for `reason`.
///
/// # Errors
///
/// A database error.
pub async fn refused(user_id: u64, call: &AiCall<'_>, reason: &str) -> laravel::Result<()> {
    record(user_id, call, "refused", reason, None).await
}

async fn record(
    user_id: u64,
    call: &AiCall<'_>,
    outcome: &str,
    reason: &str,
    client: Option<(u64, &str)>,
) -> laravel::Result<()> {
    let (door, kind, model) = (call.door, call.kind, call.model);
    let (cleared, context) = (call.cleared_up_to.label(), call.context.label());
    let reason: String = reason.chars().take(255).collect();
    let client_id = client.map(|(id, _)| id.cast_signed());
    let command = client.map(|(_, command)| command);
    let now = laravel::now().timestamp();
    laravel::db::query!(
        "INSERT INTO ai_calls (user_id, door, kind, model, cleared_up_to, context_class, outcome, reason, client_id, command, created_at)
         VALUES ({user_id}, {door}, {kind}, {model}, {cleared}, {context}, {outcome}, {reason}, {client_id}, {command}, {now})"
    )
    .statement()
    .await?;
    Ok(())
}

/// One logged call as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallView {
    pub id: u64,
    /// Whether the call is the reader's own.
    pub own: bool,
    pub door: String,
    pub kind: String,
    pub model: String,
    pub cleared_up_to: String,
    pub context_class: String,
    pub outcome: String,
    pub reason: String,
    /// RFC 3339.
    pub created_at: String,
}

/// id, user, door, kind, model, cleared, context, outcome, reason, created.
type CallRow = (
    i64,
    i64,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    laravel::time::Timestamp,
);

/// The newest logged calls `user_id` may read: every call for a holder of
/// the clearing key on the root, else their own.
///
/// # Errors
///
/// A database error.
pub async fn list(user: &crate::models::User) -> laravel::Result<Vec<CallView>> {
    let everyone = super::require_clear(user).await.is_ok();
    let user_id = user.id.cast_signed();
    let rows: Vec<CallRow> = laravel::db::query!(
        "SELECT id, user_id, door, kind, model, cleared_up_to, context_class, outcome, reason, created_at
           FROM ai_calls WHERE {everyone} OR user_id = {user_id} ORDER BY id DESC LIMIT {LISTED}"
    )
    .select_as()
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, owner, door, kind, model, cleared_up_to, context_class, outcome, reason, created_at)| CallView {
                id: id.unsigned_abs(),
                own: owner == user_id,
                door,
                kind,
                model,
                cleared_up_to,
                context_class,
                outcome,
                reason,
                created_at: created_at.to_string(),
            },
        )
        .collect())
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.ai_calls.index",
        method: Method::Get,
        path: "/api/ai-calls",
        status: 200,
        description: "Lists the newest AI calls the platform sent to a model or refused (CLS-03): door, connection \
            kind, model, the class the model is cleared for, the highest class of the context, outcome and reason; \
            never content. A holder of data_access.connections.clear at the root reads every call, everyone else \
            their own.",
        input_schema: || json!({ "type": "object", "additionalProperties": false }),
        run: index,
    }
}

inventory::submit! {
    ShowsNoPersons {
        command: "data_access.ai_calls.index",
        reason: "calls are marked only as the reader's own or not; nobody else is named",
    }
}

fn index(call: Call) -> CommandFuture {
    Box::pin(async move {
        let calls = list(&call.user).await?;
        Ok::<Value, laravel::Error>(json!({ "calls": calls }))
    })
}

/// The future of an [`AiModels`] source: each connection kind with the
/// models it offers.
pub type ModelsFuture = std::pin::Pin<Box<dyn Future<Output = laravel::Result<Vec<(String, Vec<String>)>>> + Send>>;

/// Models the platform can send to, by connection kind: the BI platform
/// registers its LLM providers' models (`llm-<name>`). Listed on the page
/// "Welche KI darf was" (CLS-03.14).
pub struct AiModels {
    /// The bundle that owns the models.
    pub bundle: &'static str,
    pub models: fn() -> ModelsFuture,
}

inventory::collect!(AiModels);

/// One row of the matrix: a model of a connection kind, the class it is
/// cleared for and, per class the zone admits, whether a context of that
/// class may go to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MatrixRow {
    pub kind: String,
    /// Empty for the MCP door, which stands for every client behind it.
    pub model: String,
    pub cleared_up_to: String,
    pub allowed: Vec<bool>,
}

/// Which AI may get what (CLS-03.14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Matrix {
    /// The classes this zone admits, in order; `allowed` follows them.
    pub classes: Vec<String>,
    pub rows: Vec<MatrixRow>,
}

/// The matrix of every model and the MCP door against the classes the
/// zone admits.
///
/// # Errors
///
/// A database error.
pub async fn matrix() -> laravel::Result<Matrix> {
    let classes: Vec<InformationClass> = [InformationClass::V1, InformationClass::V2, InformationClass::V3]
        .into_iter()
        .filter(|class| crate::zones::ZONE.admits(*class))
        .collect();
    let mut models: Vec<(String, String)> = Vec::new();
    for source in inventory::iter::<AiModels> {
        for (kind, names) in (source.models)().await? {
            models.extend(names.into_iter().map(|model| (kind.clone(), model)));
        }
    }
    models.sort();
    models.push((super::MCP_KIND.to_owned(), String::new()));
    let mut rows = Vec::new();
    for (kind, model) in models {
        let cleared = super::cleared(&kind).await?;
        rows.push(MatrixRow {
            allowed: classes.iter().map(|class| *class <= cleared).collect(),
            kind,
            model,
            cleared_up_to: cleared.label().to_owned(),
        });
    }
    Ok(Matrix {
        classes: classes.iter().map(|class| class.label().to_owned()).collect(),
        rows,
    })
}

/// Which models may help with a context of `class` (CLS-03.9): every model
/// cleared for it, and the highest clearance any model has (`None` without
/// a model). A client model behind the MCP door gets no more than the door
/// and helps in zone N from V2 on, as the door answers it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AiHelp {
    pub models: Vec<String>,
    pub highest: Option<&'static str>,
}

/// [`AiHelp`] for a context of `class`.
///
/// # Errors
///
/// A database error.
pub async fn help_for(class: InformationClass) -> laravel::Result<AiHelp> {
    let door = super::answers::door_ceiling().await;
    let mut models = Vec::new();
    let mut highest: Option<InformationClass> = None;
    for source in inventory::iter::<AiModels> {
        for (kind, names) in (source.models)().await? {
            let mut cleared = super::cleared(&kind).await?;
            // What a client gets: no more than the door, and in zone N every
            // answer without its own class counts as V2 (CLS-03.5). Client
            // tokens exist in zone N only.
            let mut needs = class;
            if kind.starts_with(super::ai_clients::KIND_PREFIX) {
                if crate::zones::ZONE != ulb_core::Zone::N {
                    continue;
                }
                cleared = cleared.min(door);
                needs = needs.max(InformationClass::V2);
            }
            for model in names {
                highest = highest.max(Some(cleared));
                if needs <= cleared {
                    models.push(model);
                }
            }
        }
    }
    models.sort();
    models.dedup();
    Ok(AiHelp {
        models,
        highest: highest.map(InformationClass::label),
    })
}

inventory::submit! {
    Command {
        bundle: CORE,
        name: "data_access.ai_clearance.matrix",
        method: Method::Get,
        path: "/api/ai-clearance",
        status: 200,
        description: "Which AI may get what (CLS-03.14): every model the platform can send to, by connection kind \
            (`llm-<name>`), and the MCP door (`mcp-client`), with the class each is cleared for and, per class \
            this zone admits, whether a context of that class may go to it. For every signed-in account.",
        input_schema: || json!({ "type": "object", "additionalProperties": false }),
        run: show_matrix,
    }
}

inventory::submit! {
    ShowsNoPersons {
        command: "data_access.ai_clearance.matrix",
        reason: "configuration: models, connection kinds and classes",
    }
}

fn show_matrix(_call: Call) -> CommandFuture {
    Box::pin(async move {
        let matrix = matrix().await?;
        Ok::<Value, laravel::Error>(json!(matrix))
    })
}
