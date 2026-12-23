//! The tickets' commands: one implementation each for REST and MCP
//! (`okf/architecture/registry.md`). A command in a space takes the space
//! from the path; a command on a ticket finds its space with a hook that
//! answers `404` for a ticket the caller may not see.

use laravel::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_tickets::rules::{self, MAX_BODY_CHARS, MAX_DESK_NAME_CHARS, MAX_PAGE, MAX_SUBJECT_CHARS, Side};

use super::{Channel, KEY, Requester, Role, TicketDesk, open_desks, own_page, space_page, visible_ticket};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceFuture, SpaceOf, to_json};
use crate::spaces::{SPACES_MANAGE, require_visible};

fn id_property() -> Value {
    json!({ "type": "integer", "minimum": 1 })
}

fn page_properties() -> Value {
    json!({
        "limit": { "type": "integer", "minimum": 1, "maximum": MAX_PAGE, "description": "Tickets per page, default 50" },
        "before": { "type": "integer", "minimum": 1, "description": "Only tickets with a smaller id (older page)" },
    })
}

fn desks_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

fn mine_schema() -> Value {
    json!({ "type": "object", "properties": page_properties(), "additionalProperties": false })
}

fn space_page_schema() -> Value {
    let mut properties = page_properties();
    properties["space_id"] = id_property();
    json!({ "type": "object", "properties": properties, "required": ["space_id"], "additionalProperties": false })
}

fn desk_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "space_id": id_property(),
            "name": { "type": "string", "minLength": 1, "maxLength": MAX_DESK_NAME_CHARS, "description": "The name requesters see" },
            "open": { "type": "boolean", "description": "Whether the desk takes new requests" },
        },
        "required": ["space_id", "name", "open"],
        "additionalProperties": false,
    })
}

fn store_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "desk_id": id_property(),
            "subject": { "type": "string", "minLength": 1, "maxLength": MAX_SUBJECT_CHARS },
            "body": { "type": "string", "minLength": 1, "maxLength": MAX_BODY_CHARS },
            "class": crate::references::classes::class_property(),
            "service": crate::references::classes::service_property(),
        },
        "required": ["desk_id", "subject", "body"],
        "additionalProperties": false,
    })
}

fn show_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "ticket_id": id_property() },
        "required": ["ticket_id"],
        "additionalProperties": false,
    })
}

fn entry_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "ticket_id": id_property(),
            "body": { "type": "string", "minLength": 1, "maxLength": MAX_BODY_CHARS },
        },
        "required": ["ticket_id", "body"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.desks.list", method: Method::Get, path: "/api/ticket-desks", status: 200,
        description: "The open desks every signed-in account can write a request to: desk id and name, sorted \
            by name.",
        input_schema: desks_schema, run: list_desks,
    }
}
inventory::submit! { CommandSpace { command: "tickets.desks.list", space: SpaceOf::Instance } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.mine", method: Method::Get, path: "/api/tickets", status: 200,
        description: "The caller's own requests, newest first, with each desk's name; `before` pages back.",
        input_schema: mine_schema, run: mine,
    }
}
inventory::submit! { CommandSpace { command: "tickets.mine", space: SpaceOf::Instance } }
// The caller's own requests are tickets, V2 whatever service they name: a
// pipeline source on this path is never below V2 (#604).
inventory::submit! {
    crate::registry::SourceOf { command: "tickets.mine", carries: crate::registry::Carries::Class(ulb_core::InformationClass::V2) }
}

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.list", method: Method::Get, path: "/api/spaces/{space_id}/tickets", status: 200,
        description: "The space's desk and its tickets, newest first, for everyone who sees the space (the \
            service team); `before` pages back. 404 if the caller may not see the space.",
        input_schema: space_page_schema, run: list,
    }
}
inventory::submit! { CommandSpace { command: "tickets.list", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.desk.update", method: Method::Put, path: "/api/spaces/{space_id}/tickets/desk",
        status: 200,
        description: "Names the space's desk and opens or closes it for new requests. Needs `spaces.manage` for \
            the space's team (403); 404 if the caller may not see the space.",
        input_schema: desk_schema, run: update_desk,
    }
}
inventory::submit! { CommandSpace { command: "tickets.desk.update", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.store", method: Method::Post, path: "/api/ticket-desks/{desk_id}/tickets",
        status: 201,
        description: "Writes a request to an open desk (`tickets.desks.list`): a new ticket with the caller as \
            requester. Every signed-in account may write; 404 for a closed or unknown desk.",
        input_schema: store_schema, run: store,
    }
}
inventory::submit! { CommandSpace { command: "tickets.store", space: SpaceOf::Object(desk_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.show", method: Method::Get, path: "/api/tickets/{ticket_id}", status: 200,
        description: "One ticket with its entries, oldest first. Readable by its requester and everyone who \
            sees its space; 404 for everyone else.",
        input_schema: show_schema, run: show,
    }
}
inventory::submit! { CommandSpace { command: "tickets.show", space: SpaceOf::Object(ticket_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.entries.store", method: Method::Post, path: "/api/tickets/{ticket_id}/entries",
        status: 201,
        description: "Answers in a ticket: the requester as requester, everyone who sees the space as the \
            service team. 404 for everyone else.",
        input_schema: entry_schema, run: add_entry,
    }
}
inventory::submit! { CommandSpace { command: "tickets.entries.store", space: SpaceOf::Object(ticket_space) } }

/// The space of the addressed desk if it is open and the bundle is on in
/// its space; `404` alike for an unknown, closed or switched-off desk, so
/// nobody learns which spaces exist (T2).
fn desk_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let desk = super::open_desk_by_id(call.id("desk_id")?).await?;
        Ok(Some(desk.space_id))
    })
}

/// The space of the addressed ticket; `404` for an unknown ticket and one
/// the caller may not see, before the switch check.
pub(super) fn ticket_space(call: &Call) -> SpaceFuture<'_> {
    Box::pin(async move {
        let (ticket, _) = visible_ticket(call.user.id, call.id("ticket_id")?).await?;
        Ok(Some(ticket.space_id))
    })
}

#[derive(Deserialize)]
struct PageInput {
    limit: Option<usize>,
    before: Option<u64>,
}

#[derive(Deserialize)]
struct SpacePageInput {
    space_id: u64,
    limit: Option<usize>,
    before: Option<u64>,
}

#[derive(Deserialize)]
struct DeskInput {
    space_id: u64,
    /// `None` when the REST middleware turned a blank text into null.
    name: Option<String>,
    open: bool,
}

#[derive(Deserialize)]
struct StoreInput {
    desk_id: u64,
    subject: Option<String>,
    body: Option<String>,
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    service: Option<String>,
}

#[derive(Deserialize)]
struct ShowInput {
    ticket_id: u64,
}

#[derive(Deserialize)]
struct EntryInput {
    ticket_id: u64,
    body: Option<String>,
}

fn desk_view(desk: &TicketDesk) -> Value {
    json!({ "id": desk.id, "space_id": desk.space_id, "name": desk.name, "open": desk.open })
}

fn list_desks(_call: Call) -> CommandFuture {
    Box::pin(async move {
        let desks = open_desks().await?;
        Ok(json!(
            desks
                .iter()
                .map(|desk| json!({ "id": desk.id, "name": desk.name }))
                .collect::<Vec<_>>()
        ))
    })
}

fn mine(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: PageInput = call.input()?;
        own_page(call.user.id, rules::page_size(input.limit), input.before).await
    })
}

fn list(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: SpacePageInput = call.input()?;
        let space = require_visible(call.user.id, input.space_id).await?;
        let mut page = space_page(call.user.id, &space, rules::page_size(input.limit), input.before).await?;
        let desk = TicketDesk::query()
            .filter(TicketDesk::space_id.eq(space.id))
            .first()
            .await?;
        page["desk"] = desk.as_ref().map_or(Value::Null, desk_view);
        Ok(page)
    })
}

fn update_desk(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: DeskInput = call.input()?;
        let space = require_visible(call.user.id, input.space_id).await?;
        let tree = crate::org::load_tree().await?;
        crate::roles::actor(call.user.id)
            .await?
            .require(&tree, SPACES_MANAGE, space.team_id)
            .map_err(|error| crate::roles::refused(&error))?;
        let name = rules::check_desk_name(input.name.as_deref().unwrap_or_default())
            .map_err(|error| super::rejected(&error))?;
        // One statement, so two managers saving at once never collide on
        // the unique space (found by the parallel e2e projects).
        let now = laravel::now().timestamp();
        let space_id = i64::try_from(space.id).map_err(|_| laravel::abort_with(500, "space ID out of range"))?;
        let open = input.open;
        laravel::db::query!(
            "INSERT INTO ticket_desks (space_id, name, open, created_at, updated_at)
             VALUES ({space_id}, {name}, {open}, {now}, {now})
             ON CONFLICT (space_id) DO UPDATE SET name = EXCLUDED.name, open = EXCLUDED.open,
             updated_at = EXCLUDED.updated_at"
        )
        .statement()
        .await?;
        let desk = TicketDesk::query()
            .filter(TicketDesk::space_id.eq(space.id))
            .first()
            .await?
            .or_abort(500)?;
        Ok(desk_view(&desk))
    })
}

fn store(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: StoreInput = call.input()?;
        let desk = super::open_desk_by_id(input.desk_id).await?;
        let ticket = super::open_ticket_classed(
            desk.space_id,
            Requester::Account(call.user.id),
            input.subject.as_deref().unwrap_or_default(),
            input.body.as_deref().unwrap_or_default(),
            Channel::Portal,
            &crate::references::classes::Asked {
                class: input.class.as_deref(),
                service: input.service.as_deref(),
            },
        )
        .await?;
        let role = super::role_of(call.user.id, &ticket).await?.unwrap_or(Role::Requester);
        super::detail(call.user.id, &ticket, role).await
    })
}

fn show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: ShowInput = call.input()?;
        let (ticket, role) = visible_ticket(call.user.id, input.ticket_id).await?;
        super::detail(call.user.id, &ticket, role).await
    })
}

fn add_entry(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: EntryInput = call.input()?;
        let (ticket, role) = visible_ticket(call.user.id, input.ticket_id).await?;
        let side = match role {
            Role::Team => Side::Team,
            Role::Requester => Side::Requester,
        };
        let entry = super::add_entry(&ticket, side, call.user.id, input.body.as_deref().unwrap_or_default()).await?;
        to_json(json!({ "id": entry.id, "ticket_id": ticket.id, "side": side }))
    })
}
