//! How the service team handles a ticket (#50, TKT-05): status by hand,
//! deadline from the SLA or by hand, internal notes. The rules are in
//! `ulb_bundle_tickets::handling`; this module stores them and offers the
//! team's commands (REST and MCP). The requester reads the status, never
//! the deadline or a note.

use laravel::model::{create, update};
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_tickets::handling::{self, Deadline, Status};
use ulb_bundle_tickets::rules::{self, MAX_BODY_CHARS, Side};

use super::commands::ticket_space;
use super::{KEY, Role, Ticket, TicketEntry, not_found, rejected, visible_ticket};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf};

fn seconds(at: Timestamp) -> i64 {
    at.as_second()
}

fn at_of(seconds: i64) -> Option<Timestamp> {
    Timestamp::from_second(seconds).ok()
}

/// The deadline in force of `ticket`.
fn deadline_of(ticket: &Ticket) -> Option<Deadline> {
    handling::deadline(ticket.manual_due_at.map(seconds), ticket.sla_due_at.map(seconds))
}

/// The ticket's status; an unknown stored value reads as `new`.
fn status_of(ticket: &Ticket) -> Status {
    Status::parse(&ticket.status).unwrap_or(Status::New)
}

/// The deadline as the interfaces show it (`at` RFC 3339, `source` `sla`
/// or `manual`, or null) and whether it has passed.
pub(super) fn deadline_view(ticket: &Ticket) -> (Value, bool) {
    let deadline = deadline_of(ticket);
    let now = seconds(laravel::now().timestamp());
    let overdue = handling::is_overdue(deadline, status_of(ticket), now);
    let view = deadline.map_or(Value::Null, |deadline| {
        json!({
            "at": at_of(deadline.at).map(|at| at.to_string()),
            "source": deadline.source,
        })
    });
    (view, overdue)
}

/// Takes the deadline out of a ticket's view: it is the team's target,
/// not the requester's to read [V].
pub(super) fn hide_deadline(view: &mut Value) {
    if let Some(object) = view.as_object_mut() {
        object.remove("deadline");
        object.remove("overdue");
    }
}

/// Whether a reader in `role` reads `entry`: internal notes are the team's.
pub(super) fn reads(role: Role, entry: &TicketEntry) -> bool {
    handling::reads_entry(role == Role::Team, entry.internal)
}

/// Sets the deadline the SLA computed for ticket `id` (bundle
/// sla-workflows calls this); `None` takes it away. A deadline set by hand
/// keeps winning.
///
/// # Errors
///
/// `404` for an unknown ticket, or a database error.
pub async fn set_sla_deadline(id: u64, due_at: Option<Timestamp>) -> laravel::Result<Ticket> {
    let mut ticket = Ticket::find(id).await?.ok_or_else(not_found)?;
    update!(ticket { sla_due_at: due_at }).await?;
    Ok(ticket)
}

fn ticket_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn status_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "ticket_id": ticket_property(),
            "status": { "type": "string", "enum": handling::status_values() },
        },
        "required": ["ticket_id", "status"],
        "additionalProperties": false,
    })
}

fn deadline_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "ticket_id": ticket_property(),
            "due_at": {
                "type": ["string", "null"],
                "format": "date-time",
                "description": "RFC 3339; null takes the hand-set deadline away, so the SLA's applies again",
            },
        },
        "required": ["ticket_id", "due_at"],
        "additionalProperties": false,
    })
}

fn note_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "ticket_id": ticket_property(),
            "body": { "type": "string", "minLength": 1, "maxLength": MAX_BODY_CHARS },
        },
        "required": ["ticket_id", "body"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.status.update", method: Method::Put, path: "/api/tickets/{ticket_id}/status",
        status: 200,
        description: "Sets a ticket's status by hand: new, open, waiting, resolved or closed. Only the service \
            team (403 for the requester); 404 for everyone else.",
        input_schema: status_schema, run: update_status,
    }
}
inventory::submit! { CommandSpace { command: "tickets.status.update", space: SpaceOf::Object(ticket_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.deadline.update", method: Method::Put, path: "/api/tickets/{ticket_id}/deadline",
        status: 200,
        description: "Sets a ticket's deadline by hand (RFC 3339, from its arrival up to 366 days later); it wins \
            over the SLA's. null takes it away. Only the service team (403 for the requester); 404 for everyone \
            else.",
        input_schema: deadline_schema, run: update_deadline,
    }
}
inventory::submit! { CommandSpace { command: "tickets.deadline.update", space: SpaceOf::Object(ticket_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.notes.store", method: Method::Post, path: "/api/tickets/{ticket_id}/notes",
        status: 201,
        description: "Writes an internal note in a ticket: the service team reads it, the requester never does \
            (not on the page, REST, MCP or by mail). Only the service team (403 for the requester); 404 for \
            everyone else.",
        input_schema: note_schema, run: store_note,
    }
}
inventory::submit! { CommandSpace { command: "tickets.notes.store", space: SpaceOf::Object(ticket_space) } }

#[derive(Deserialize)]
struct StatusInput {
    ticket_id: u64,
    status: Option<String>,
}

#[derive(Deserialize)]
struct DeadlineInput {
    ticket_id: u64,
    due_at: Option<String>,
}

#[derive(Deserialize)]
struct NoteInput {
    ticket_id: u64,
    body: Option<String>,
}

/// The ticket `id` for the service team: `404` for who may not see it,
/// `403` for its requester.
pub(super) async fn team_ticket(user_id: u64, id: u64) -> laravel::Result<Ticket> {
    let (ticket, role) = visible_ticket(user_id, id).await?;
    if role != Role::Team {
        return Err(laravel::abort_with(403, "only the service team handles a ticket"));
    }
    Ok(ticket)
}

fn update_status(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StatusInput = call.input()?;
        let mut ticket = team_ticket(call.user.id, input.ticket_id).await?;
        let status = input
            .status
            .as_deref()
            .and_then(Status::parse)
            .ok_or_else(|| laravel::abort_with(422, "Diesen Status gibt es nicht."))?;
        update!(ticket {
            status: status.as_str()
        })
        .await?;
        super::detail(call.user.id, &ticket, Role::Team).await
    })
}

fn update_deadline(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: DeadlineInput = call.input()?;
        let mut ticket = team_ticket(call.user.id, input.ticket_id).await?;
        let due_at = match input.due_at.as_deref() {
            None => None,
            Some(raw) => {
                let at: Timestamp = raw
                    .parse()
                    .map_err(|_| laravel::abort_with(422, "Die Frist ist keine Zeitangabe nach RFC 3339."))?;
                let at = handling::check_deadline(seconds(at), seconds(ticket.created_at))
                    .map_err(|error| laravel::abort_with(422, error.to_string()))?;
                at_of(at)
            }
        };
        update!(ticket { manual_due_at: due_at }).await?;
        super::detail(call.user.id, &ticket, Role::Team).await
    })
}

fn store_note(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: NoteInput = call.input()?;
        let ticket = team_ticket(call.user.id, input.ticket_id).await?;
        let body = rules::check_body(input.body.as_deref().unwrap_or_default()).map_err(|error| rejected(&error))?;
        let note = laravel::db::transaction(async |_| {
            crate::references::personal_data::propose_added(super::rules::PREFIX, ticket.id, ticket.space_id, &body)
                .await?;
            create!(TicketEntry {
                ticket_id: ticket.id,
                side: Side::Team.as_str(),
                author_id: Some(call.user.id),
                body: body.clone(),
                internal: true
            })
            .await
        })
        .await?;
        Ok(json!({ "id": note.id, "ticket_id": ticket.id, "side": Side::Team, "internal": true }))
    })
}
