//! The agent's proposal cards (#826, slice 5, CHT-09.4, `okf/architecture/
//! ai-agent-proposals.md`). A writing tool call is stored as a row of
//! `ai_agent_proposals`; whoever sees the card (the asker in the private
//! conversation, everyone who sees the space in a room) may reject it, and a
//! person who may run the command confirms it: the command then runs once,
//! through the registry, **as the confirming person**. The agent has none of
//! the three commands as a tool.

use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use ulb_bundle_ai_agent::cards::{self, MAX_PENDING, Shown, Stored};

use super::{AgentProposal, KEY, audit, tools};
use crate::models::User;
use crate::registry::{
    self, Call, Command, CommandFuture, CommandSpace, Method, NeverForAgent, ShowsNoPersons, SpaceFuture, SpaceOf,
};

/// Most cards one list shows.
const LIST_LIMIT: u64 = 100;

fn unix_now() -> i64 {
    laravel::now().timestamp().as_second()
}

fn state_of(row: &AgentProposal) -> Stored {
    Stored::parse(&row.state).unwrap_or(Stored::Failed)
}

fn made_at(row: &AgentProposal) -> i64 {
    row.created_at.as_second()
}

/// Stores a proposal of `command` for `user_id`, made in `space_id` (none
/// in the private conversation). `None` when the person already has
/// [`MAX_PENDING`] waiting proposals: nothing is stored then.
///
/// # Errors
///
/// A database error.
pub async fn store(
    user_id: u64,
    command: &str,
    input: &Map<String, Value>,
    space_id: Option<u64>,
) -> laravel::Result<Option<u64>> {
    let input_text = Value::Object(input.clone()).to_string();
    let now = laravel::now().timestamp();
    let oldest = cards::oldest_decidable(now.as_second());
    let max = MAX_PENDING;
    // One transaction per asker: the lock makes a parallel call count after this one inserted.
    let id: Option<i64> = laravel::db::transaction(async |_| {
        laravel::db::query!("SELECT pg_advisory_xact_lock({user_id})")
            .statement()
            .await?;
        laravel::db::query!(
            "INSERT INTO ai_agent_proposals (user_id, space_id, command, input, state, created_at, updated_at)
             SELECT {user_id}, {space_id}, {command}, CAST({input_text} AS jsonb), 'pending', {now}, {now}
             WHERE (SELECT COUNT(*) FROM ai_agent_proposals
                    WHERE user_id = {user_id} AND state = 'pending'
                      AND EXTRACT(EPOCH FROM created_at)::bigint >= {oldest}) < {max}
             RETURNING id"
        )
        .scalar()
        .await
    })
    .await?;
    let Some(id) = id else {
        return Ok(None);
    };
    audit::record(
        user_id,
        "proposal.created",
        json!({ "proposal": id, "tool": command, "space": space_id }),
    )
    .await?;
    Ok(u64::try_from(id).ok())
}

fn command_named(name: &str) -> Option<&'static Command> {
    registry::commands().into_iter().find(|command| command.name == name)
}

/// The command of a card if `user` may decide it: the agent is on, the
/// command is still on the allow-list and the bundle is on, and `user`
/// may run it.
async fn decidable_by(user: &User, name: &str) -> laravel::Result<Option<&'static Command>> {
    Ok(tools::offered_to(user)
        .await?
        .into_iter()
        .find(|command| command.name == name))
}

/// The card `id` as `user` may see it: `404` for one that does not exist,
/// another person's private one, or one of a space `user` does not see.
async fn visible_row(user: &User, id: u64) -> laravel::Result<AgentProposal> {
    let row = AgentProposal::find(id).await?.or_abort(404)?;
    match row.space_id {
        Some(space) => {
            crate::spaces::require_visible(user.id, space).await?;
        }
        None if row.user_id == user.id => {}
        None => return Err(laravel::abort_with(404, "not found")),
    }
    Ok(row)
}

fn card(user: &User, row: &AgentProposal, now: i64, offered: &[&'static Command]) -> Value {
    let shown = cards::shown(state_of(row), made_at(row), now);
    let known = command_named(&row.command);
    let may_run = offered.iter().any(|command| command.name == row.command);
    json!({
        "id": row.id,
        "command": row.command,
        "description": known.map_or("", |command| command.description),
        "input": row.input.0,
        "state": shown.as_str(),
        "status": row.status,
        "space_id": row.space_id,
        "mine": row.user_id == user.id,
        "can_decide": cards::offers_decision(shown, may_run),
        "can_reject": cards::offers_decision(shown, row.user_id == user.id),
        "at": row.created_at.to_string(),
        "expires_at": made_at(row).saturating_add(ulb_bundle_ai_agent::rules::PROPOSAL_TTL_SECS),
    })
}

/// The cards of the private conversation of `user`, or, with `space`, of
/// that space (`404` when `user` does not see it): newest last, decided and
/// expired ones for seven days.
///
/// # Errors
///
/// `404` for an unseen space; a database error.
pub async fn show(user: &User, space: Option<u64>) -> laravel::Result<Value> {
    let query = match space {
        Some(space) => {
            crate::spaces::require_visible(user.id, space).await?;
            AgentProposal::query().filter(AgentProposal::space_id.eq(space))
        }
        None => AgentProposal::query().filter(AgentProposal::space_id.is_null() & AgentProposal::user_id.eq(user.id)),
    };
    let mut rows = query.order_by(AgentProposal::id.desc()).limit(LIST_LIMIT).get().await?;
    rows.reverse();
    let now = unix_now();
    let offered = tools::offered_to(user).await?;
    let listed: Vec<Value> = rows
        .iter()
        .filter(|row| cards::listed(made_at(row), now))
        .map(|row| card(user, row, now, &offered))
        .collect();
    Ok(json!({ "cards": listed }))
}

/// Why a card cannot be decided now.
fn undecidable(shown: Shown) -> Option<laravel::Error> {
    match shown {
        Shown::Pending => None,
        Shown::Expired => Some(laravel::abort_with(410, "Der Vorschlag ist abgelaufen.")),
        Shown::Confirmed | Shown::Failed | Shown::Rejected => Some(laravel::abort_with(
            409,
            "Der Vorschlag wurde schon bestätigt oder abgelehnt.",
        )),
    }
}

/// Claims a waiting proposal for a decision, once: only one caller gets it.
async fn claim(id: u64, to: Stored, by: u64, now: i64) -> laravel::Result<bool> {
    let state = to.as_str();
    let oldest = cards::oldest_decidable(now);
    let at = laravel::now().timestamp();
    let claimed: Option<i64> = laravel::db::query!(
        "UPDATE ai_agent_proposals SET state = {state}, decided_by = {by}, decided_at = {at}, updated_at = {at}
         WHERE id = {id} AND state = 'pending' AND EXTRACT(EPOCH FROM created_at)::bigint >= {oldest}
         RETURNING id"
    )
    .scalar()
    .await?;
    Ok(claimed.is_some())
}

/// Whether the refusal `status` of a confirmed command leaves the proposal
/// pending: no right, or the write limit; commands check both before they
/// write, so nothing ran and the proposal is not at fault.
#[must_use]
pub const fn is_release(status: u16) -> bool {
    matches!(status, 403 | 429)
}

/// Gives a claimed proposal back: nothing ran.
async fn release(id: u64) -> laravel::Result<()> {
    let at = laravel::now().timestamp();
    laravel::db::query!(
        "UPDATE ai_agent_proposals SET state = 'pending', decided_by = NULL, decided_at = NULL, updated_at = {at}
         WHERE id = {id} AND state = 'confirmed' AND status IS NULL"
    )
    .statement()
    .await?;
    Ok(())
}

async fn finish(id: u64, state: Stored, status: u16) -> laravel::Result<()> {
    let state = state.as_str();
    let status = i32::from(status);
    let at = laravel::now().timestamp();
    laravel::db::query!(
        "UPDATE ai_agent_proposals SET state = {state}, status = {status}, updated_at = {at} WHERE id = {id}"
    )
    .statement()
    .await?;
    Ok(())
}

/// Confirms the card `id` as `user`: runs its command once, as `user`.
///
/// # Errors
///
/// `404` for a card `user` does not see; `410` for an expired one; `409`
/// for one decided already (also by a parallel call); `403` when `user`
/// may not run the command or the agent may no longer use it (the card
/// stays pending); else the refusal or error of the command itself, with
/// the card ended as failed.
pub async fn confirm(user: User, id: u64) -> laravel::Result<Value> {
    let row = visible_row(&user, id).await?;
    let now = unix_now();
    if let Some(refusal) = undecidable(cards::shown(state_of(&row), made_at(&row), now)) {
        return Err(refusal);
    }
    let Some(command) = decidable_by(&user, &row.command).await? else {
        return Err(laravel::abort_with(
            403,
            "Sie dürfen diesen Befehl nicht ausführen, oder der Agent darf ihn nicht mehr vorschlagen.",
        ));
    };
    let input = row.input.0.as_object().cloned().unwrap_or_default();
    if let Some(space) = row.space_id
        && !tools::in_space(command, &user, &input, space).await?
    {
        return Err(laravel::abort_with(
            409,
            "Der Vorschlag passt nicht mehr zu diesem Raum.",
        ));
    }
    if !claim(id, Stored::Confirmed, user.id, now).await? {
        return Err(laravel::abort_with(
            409,
            "Der Vorschlag wurde schon bestätigt oder abgelehnt.",
        ));
    }
    let tool = command.name;
    audit::record(
        user.id,
        "proposal.confirmed",
        json!({ "proposal": id, "tool": tool, "asker": row.user_id, "space": row.space_id }),
    )
    .await?;
    let user_id = user.id;
    match registry::execute(command, user, input).await {
        Ok(result) => {
            finish(id, Stored::Confirmed, 200).await?;
            Ok(json!({ "id": id, "state": "confirmed", "status": 200, "result": result }))
        }
        Err(error) => {
            let status = error.status().as_u16();
            // A refusal that ran nothing and says nothing against the proposal
            // (no right, limit reached) leaves it for someone else.
            if is_release(status) {
                release(id).await?;
                audit::record(
                    user_id,
                    "proposal.refused",
                    json!({ "proposal": id, "tool": tool, "status": status }),
                )
                .await?;
                return Err(error);
            }
            finish(id, Stored::Failed, status).await?;
            audit::record(
                user_id,
                "proposal.failed",
                json!({ "proposal": id, "tool": tool, "status": status }),
            )
            .await?;
            Err(error)
        }
    }
}

/// Rejects the card `id` as `user`: only the asker (anyone else who sees the
/// card could burn a proposal for those who may run it).
///
/// # Errors
///
/// `404` for a card `user` does not see; `410` expired; `409` decided
/// already; `403` for anyone but the asker.
pub async fn reject(user: &User, id: u64) -> laravel::Result<Value> {
    let row = visible_row(user, id).await?;
    let now = unix_now();
    if let Some(refusal) = undecidable(cards::shown(state_of(&row), made_at(&row), now)) {
        return Err(refusal);
    }
    if row.user_id != user.id {
        return Err(laravel::abort_with(403, "Sie dürfen diesen Vorschlag nicht ablehnen."));
    }
    if !claim(id, Stored::Rejected, user.id, now).await? {
        return Err(laravel::abort_with(
            409,
            "Der Vorschlag wurde schon bestätigt oder abgelehnt.",
        ));
    }
    audit::record(
        user.id,
        "proposal.rejected",
        json!({ "proposal": id, "tool": row.command, "asker": row.user_id, "space": row.space_id }),
    )
    .await?;
    Ok(json!({ "id": id, "state": "rejected" }))
}

#[derive(Deserialize)]
struct ShowInput {
    space: Option<u64>,
}

fn show_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space": { "type": "integer", "minimum": 1, "description": "Space id; without it, the cards of your private conversation" } },
        "additionalProperties": false,
    })
}

fn decide_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "id": { "type": "integer", "minimum": 1 } },
        "required": ["id"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.proposals.show", method: Method::Get, path: "/api/ai-agent/proposals", status: 200,
        description: "Shows the agent's proposal cards of your private conversation, or of a space you see: the \\
            command, its arguments, the state and whether you may decide it.",
        input_schema: show_schema, run: run_show,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.proposals.show", space: SpaceOf::Instance } }
inventory::submit! {
    ShowsNoPersons {
        command: "ai_agent.proposals.show",
        reason: "a card names no person: only whether it is yours",
    }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.proposals.confirm", method: Method::Post,
        path: "/api/ai-agent/proposals/confirm", status: 200,
        description: "Confirms a proposal card of the agent: runs its command once, with your rights, if you may \\
            run it. Expires 24 hours after the proposal.",
        input_schema: decide_schema, run: run_confirm,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.proposals.confirm", space: SpaceOf::Object(space_of_proposal) } }
inventory::submit! {
    NeverForAgent { command: "ai_agent.proposals.confirm", reason: "the agent must not confirm its own proposals" }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "ai_agent.proposals.reject", method: Method::Post,
        path: "/api/ai-agent/proposals/reject", status: 200,
        description: "Rejects a proposal card of the agent; nothing runs.",
        input_schema: decide_schema, run: run_reject,
    }
}
inventory::submit! { CommandSpace { command: "ai_agent.proposals.reject", space: SpaceOf::Object(space_of_proposal) } }
inventory::submit! {
    NeverForAgent { command: "ai_agent.proposals.reject", reason: "the agent must not decide its own proposals" }
}

/// The space of a card; `404` for one the caller does not see.
fn space_of_proposal(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let row = visible_row(&call.user, call.id("id")?).await?;
        Ok(row.space_id)
    })
}

fn run_show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ShowInput = call.input()?;
        show(&call.user, input.space).await
    })
}

fn run_confirm(call: Call) -> CommandFuture {
    Box::pin(async move {
        let id = call.id("id")?;
        confirm(call.user, id).await
    })
}

fn run_reject(call: Call) -> CommandFuture {
    Box::pin(async move {
        let id = call.id("id")?;
        reject(&call.user, id).await
    })
}
