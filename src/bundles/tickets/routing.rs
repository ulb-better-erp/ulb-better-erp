//! Distribution of tickets (#52, TKT-10, `okf/architecture/tickets.md`):
//! the team pulls the next free ticket of its queue (`tickets.pull`), a
//! person assigns themselves a ticket and gives it back (`tickets.assign`,
//! `tickets.release`), the department head pushes a ticket to another team
//! (`tickets.route`), and suggestions of other bundles fill a slot
//! (`RoutingSuggester`, filled by ai-agent). The decisions are in
//! `ulb_bundle_tickets::routing`.
//!
//! One holder per ticket: a unique row per ticket in `ticket_assignments`,
//! written with `ON CONFLICT DO NOTHING`, so two people taking the same
//! ticket at once cannot both win (`okf/ai-control/concurrency.md`).

use std::future::Future;
use std::pin::Pin;

use laravel::db;
use laravel::model::model;
use laravel::time::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use ulb_bundle_tickets::routing::{self, Assignment, RoutingError, Suggestion};
use ulb_core::{Classified, InformationClass};

use super::commands::ticket_space;
use super::{KEY, Role, Ticket, TicketDesk, not_found, visible_ticket};
use crate::registry::{Call, Command, CommandFuture, CommandSpace, Method, SpaceOf};
use crate::spaces::{Space, require_visible};

/// Push tickets between the teams in the scope and take back anyone's
/// assignment (the department head, TKT-10).
pub const TICKETS_ROUTE: &str = "tickets.route";

inventory::submit! {
    crate::roles::PermissionEntry {
        key: TICKETS_ROUTE,
        root_only: false,
        description: "Push tickets to another team in the scope and take back anyone's ticket assignment.",
    }
}

/// Who holds a ticket (#52). At most one row per ticket.
#[model(table = "ticket_assignments")]
pub struct TicketAssignment {
    pub id: u64,
    pub ticket_id: u64,
    pub assignee_id: u64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Who works on a ticket of a V2 space: intranet data, like the ticket.
impl Classified for TicketAssignment {
    const CLASS: InformationClass = InformationClass::V2;
}

/// What a suggester learns about a ticket. It reads more through the
/// commands with its own rights, if it needs more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketFacts {
    /// The ticket's id.
    pub ticket_id: u64,
    /// The space it lies in.
    pub space_id: u64,
    /// Its subject.
    pub subject: String,
}

/// What a suggester answers.
pub type SuggestFuture = Pin<Box<dyn Future<Output = laravel::Result<Vec<Suggestion>>> + Send>>;

/// The slot for distribution suggestions (TKT-10: "a slot for AI
/// suggestions, filled by ai-agent"). A bundle registers one with
/// `inventory::submit!` in its own file. Suggestions are only shown; a
/// person applies one with `tickets.route` or `tickets.assign`. A failing
/// suggester is skipped, so it never blocks the ticket.
pub struct RoutingSuggester {
    /// The suggester's name, shown as the suggestion's source.
    pub name: &'static str,
    /// Suggestions for one ticket.
    pub suggest: fn(TicketFacts) -> SuggestFuture,
}

inventory::collect!(RoutingSuggester);

fn refused(error: RoutingError) -> laravel::Error {
    laravel::abort_with(error.status(), error.to_string())
}

fn ticket_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "ticket_id": { "type": "integer", "minimum": 1 } },
        "required": ["ticket_id"],
        "additionalProperties": false,
    })
}

fn pull_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "space_id": { "type": "integer", "minimum": 1 } },
        "required": ["space_id"],
        "additionalProperties": false,
    })
}

fn route_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "ticket_id": { "type": "integer", "minimum": 1 },
            "to_space_id": { "type": "integer", "minimum": 1, "description": "The space of the team to push to" },
        },
        "required": ["ticket_id", "to_space_id"],
        "additionalProperties": false,
    })
}

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.routing.show", method: Method::Get, path: "/api/tickets/{ticket_id}/routing",
        status: 200,
        description: "Who holds the ticket, whether the caller may take it or push it, the teams it can be pushed \
            to, and suggestions (ai-agent). For everyone who sees the ticket's space; 404 for everyone else, the \
            requester too.",
        input_schema: ticket_schema, run: show,
    }
}
inventory::submit! { CommandSpace { command: "tickets.routing.show", space: SpaceOf::Object(ticket_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.pull", method: Method::Post, path: "/api/spaces/{space_id}/tickets/pull",
        status: 200,
        description: "Pulls the oldest free new ticket of the space's queue, not one the caller asked for, and \
            assigns it to the caller. Only members of the space's team (403); 404 when the queue has no free ticket or the space is not visible.",
        input_schema: pull_schema, run: pull,
    }
}
inventory::submit! { CommandSpace { command: "tickets.pull", space: SpaceOf::Path } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.assign", method: Method::Post, path: "/api/tickets/{ticket_id}/assignment",
        status: 200,
        description: "Assigns the ticket to the caller. Only members of the space's team (403); 409 when someone \
            else holds it.",
        input_schema: ticket_schema, run: assign,
    }
}
inventory::submit! { CommandSpace { command: "tickets.assign", space: SpaceOf::Object(ticket_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.release", method: Method::Delete, path: "/api/tickets/{ticket_id}/assignment",
        status: 200,
        description: "Gives the ticket back to the queue. Its holder may, and who holds `tickets.route` for the \
            space's team (403).",
        input_schema: ticket_schema, run: release,
    }
}
inventory::submit! { CommandSpace { command: "tickets.release", space: SpaceOf::Object(ticket_space) } }

inventory::submit! {
    Command {
        bundle: KEY, name: "tickets.route", method: Method::Post, path: "/api/tickets/{ticket_id}/route",
        status: 200,
        description: "Pushes the ticket to another team's space; its assignment ends. Needs `tickets.route` for \
            both teams (403); 404 for a space the caller does not see or where tickets are off; 409 when the \
            ticket moved meanwhile.",
        input_schema: route_schema, run: route,
    }
}
inventory::submit! { CommandSpace { command: "tickets.route", space: SpaceOf::Object(ticket_space) } }

#[derive(Deserialize)]
struct TicketInput {
    ticket_id: u64,
}

#[derive(Deserialize)]
struct PullInput {
    space_id: u64,
}

#[derive(Deserialize)]
struct RouteInput {
    ticket_id: u64,
    to_space_id: u64,
}

/// The ticket for who sees its space; the requester alone gets `404`.
async fn team_ticket(user_id: u64, ticket_id: u64) -> laravel::Result<(Ticket, Space)> {
    let (ticket, role) = visible_ticket(user_id, ticket_id).await?;
    if role != Role::Team {
        return Err(not_found());
    }
    let space = Space::find(ticket.space_id).await?.ok_or_else(not_found)?;
    Ok((ticket, space))
}

/// Whether `user_id` is a member of `team_id` itself.
async fn is_member(user_id: u64, team_id: u64) -> laravel::Result<bool> {
    Ok(crate::org::units_of(user_id).await?.contains(&team_id))
}

/// Whether `user_id` holds `tickets.route` for `team_id`.
async fn routes(user_id: u64, team_id: u64) -> laravel::Result<bool> {
    let tree = crate::org::load_tree().await?;
    Ok(crate::roles::actor(user_id).await?.holds(&tree, TICKETS_ROUTE, team_id))
}

/// The holder of `ticket_id`, if any.
pub async fn holder(ticket_id: u64) -> laravel::Result<Option<u64>> {
    Ok(TicketAssignment::query()
        .filter(TicketAssignment::ticket_id.eq(ticket_id))
        .first()
        .await?
        .map(|assignment| assignment.assignee_id))
}

/// Assigns `ticket_id` to `user_id` unless someone holds it; whether this
/// call won.
async fn take(ticket_id: u64, user_id: u64) -> laravel::Result<bool> {
    let now = laravel::now().timestamp();
    let (ticket, user) = (to_i64(ticket_id)?, to_i64(user_id)?);
    let id: Option<i64> = db::query!(
        "INSERT INTO ticket_assignments (ticket_id, assignee_id, created_at, updated_at)
         VALUES ({ticket}, {user}, {now}, {now})
         ON CONFLICT (ticket_id) DO NOTHING RETURNING id"
    )
    .insert_returning_id()
    .await?;
    Ok(id.is_some())
}

fn to_i64(id: u64) -> laravel::Result<i64> {
    i64::try_from(id).map_err(|_| laravel::abort_with(500, "id out of range"))
}

/// The answer of the writing commands: the ticket and its holder.
fn assignment_view(ticket: &Ticket, assignee_id: Option<u64>) -> Value {
    json!({
        "ticket_id": ticket.id,
        "ref": ulb_bundle_tickets::rules::ticket_id(ticket.id),
        "space_id": ticket.space_id,
        "assignee_id": assignee_id,
    })
}

fn show(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: TicketInput = call.input()?;
        let user_id = call.user.id;
        let (ticket, space) = team_ticket(user_id, input.ticket_id).await?;
        let holder = holder(ticket.id).await?;
        let member = is_member(user_id, space.team_id).await?;
        let may_route = routes(user_id, space.team_id).await?;
        let sees_persons = crate::org::sees_persons_in(user_id, Some(space.team_id)).await?;
        let named = |id: Option<u64>| id.filter(|id| sees_persons || *id == user_id);
        let targets = if may_route {
            targets(user_id, space.id).await?
        } else {
            Vec::new()
        };
        let target_ids: Vec<u64> = targets.iter().filter_map(|t| t["space_id"].as_u64()).collect();
        let mut space_ids = target_ids.clone();
        space_ids.push(space.id);
        let members = if sees_persons {
            team_members(space.team_id).await?
        } else {
            Vec::new()
        };
        let facts = TicketFacts {
            ticket_id: ticket.id,
            space_id: ticket.space_id,
            subject: ticket.subject.clone(),
        };
        let suggestions = routing::keep_suggestions(suggestions(&facts).await, &space_ids, &members);
        let mut persons: Vec<u64> = suggestions.iter().filter_map(|s| s.assignee_id).collect();
        persons.extend(named(holder));
        let names = super::names(persons).await?;
        let suggestions: Vec<Value> = suggestions
            .into_iter()
            .map(|s| {
                let target = targets.iter().find(|t| t["space_id"].as_u64() == s.space_id);
                json!({
                    "source": s.source,
                    "space_id": s.space_id,
                    "space": target.map(|t| t["name"].clone()),
                    "assignee_id": s.assignee_id,
                    "assignee": super::name_of(&names, s.assignee_id),
                    "reason": s.reason,
                })
            })
            .collect();
        Ok(json!({
            "ticket_id": ticket.id,
            "assigned": holder.is_some(),
            "mine": holder == Some(user_id),
            "assignee": named(holder).map(|id| json!({ "id": id, "name": super::name_of(&names, Some(id)) })),
            "may_take": member && holder.is_none(),
            "may_release": holder.is_some() && (holder == Some(user_id) || may_route),
            "may_route": may_route,
            "targets": targets,
            "suggestions": suggestions,
        }))
    })
}

/// The members of `team_id`: whom a suggestion may name.
async fn team_members(team_id: u64) -> laravel::Result<Vec<u64>> {
    crate::org::OrgUnitMember::query()
        .filter(crate::org::OrgUnitMember::org_unit_id.eq(team_id))
        .pluck(crate::org::OrgUnitMember::user_id)
        .await
}

/// Every registered suggester's suggestions, in registration order; a
/// failing suggester gives none.
async fn suggestions(facts: &TicketFacts) -> Vec<Suggestion> {
    let mut all = Vec::new();
    for suggester in inventory::iter::<RoutingSuggester> {
        if let Ok(found) = (suggester.suggest)(facts.clone()).await {
            all.extend(found.into_iter().map(|mut s| {
                suggester.name.clone_into(&mut s.source);
                s
            }));
        }
    }
    all
}

/// The spaces `user_id` may push a ticket of `from` to: tickets on there,
/// `tickets.route` for its team; with each desk's name or the space's.
async fn targets(user_id: u64, from: u64) -> laravel::Result<Vec<Value>> {
    let tree = crate::org::load_tree().await?;
    let actor = crate::roles::actor(user_id).await?;
    let spaces: Vec<Space> = Space::query()
        .order_by(Space::name)
        .get()
        .await?
        .into_iter()
        .filter(|space| space.id != from)
        .filter(|space| actor.holds(&tree, TICKETS_ROUTE, space.team_id))
        .collect();
    let mut visible = Vec::new();
    for space in spaces {
        if super::is_on_in(space.id).await? && require_visible(user_id, space.id).await.is_ok() {
            visible.push(json!({ "space_id": space.id, "name": space.name }));
        }
    }
    Ok(visible)
}

fn pull(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: PullInput = call.input()?;
        let user_id = call.user.id;
        let space = require_visible(user_id, input.space_id).await?;
        if !is_member(user_id, space.team_id).await? {
            return Err(refused(RoutingError::NotMember));
        }
        let (space_id, user) = (to_i64(space.id)?, to_i64(user_id)?);
        let now = laravel::now().timestamp();
        // A V3 ticket only for a puller cleared for V3 on the team (CLS-02.9).
        let cleared = crate::references::classes::cleared_for_v3(user_id, space.team_id).await?;
        // The oldest free new ticket that the caller did not ask for
        // themselves (they stay its requester, #49); a row another puller
        // locks is skipped, so two pulls at once take two tickets.
        let assignment: Option<i64> = db::query!(
            "INSERT INTO ticket_assignments (ticket_id, assignee_id, created_at, updated_at)
             SELECT t.id, {user}, {now}, {now} FROM tickets t
             WHERE t.space_id = {space_id} AND t.status = 'new'
               AND t.requester_id IS DISTINCT FROM {user}
               AND NOT EXISTS (SELECT 1 FROM ticket_assignments a WHERE a.ticket_id = t.id)
               AND NOT EXISTS (SELECT 1 FROM v4_flags f WHERE f.artifact_prefix = 'TK' AND f.artifact_number = t.id)
               AND ({cleared} OR NOT EXISTS (SELECT 1 FROM artifact_classes c
                   WHERE c.artifact_prefix = 'TK' AND c.artifact_number = t.id AND c.class NOT IN ('V1', 'V2')))
             ORDER BY t.id LIMIT 1 FOR UPDATE SKIP LOCKED
             ON CONFLICT (ticket_id) DO NOTHING RETURNING id"
        )
        .insert_returning_id()
        .await?;
        let assignment = match assignment {
            Some(id) => TicketAssignment::find(id.unsigned_abs()).await?,
            None => None,
        };
        let assignment = assignment.ok_or_else(|| refused(RoutingError::NothingToPull))?;
        let ticket = Ticket::find(assignment.ticket_id).await?.ok_or_else(not_found)?;
        Ok(assignment_view(&ticket, Some(user_id)))
    })
}

fn assign(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: TicketInput = call.input()?;
        let user_id = call.user.id;
        let (ticket, space) = team_ticket(user_id, input.ticket_id).await?;
        let member = is_member(user_id, space.team_id).await?;
        let current = holder(ticket.id).await?;
        if routing::assign_self(user_id, current, member).map_err(refused)? == Assignment::Assign
            && !take(ticket.id, user_id).await?
        {
            // Someone took it between the read and the write.
            let now_held = holder(ticket.id).await?;
            routing::assign_self(user_id, now_held, member).map_err(refused)?;
        }
        Ok(assignment_view(&ticket, Some(user_id)))
    })
}

fn release(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: TicketInput = call.input()?;
        let user_id = call.user.id;
        let (ticket, space) = team_ticket(user_id, input.ticket_id).await?;
        let current = holder(ticket.id).await?;
        let may_route = routes(user_id, space.team_id).await?;
        if let (Assignment::Release, Some(current)) =
            (routing::release(user_id, current, may_route).map_err(refused)?, current)
        {
            // Only the holder that was read: a newer holder stays.
            TicketAssignment::query()
                .filter(TicketAssignment::ticket_id.eq(ticket.id) & TicketAssignment::assignee_id.eq(current))
                .delete()
                .await?;
        }
        Ok(assignment_view(&ticket, holder(ticket.id).await?))
    })
}

fn route(call: Call) -> CommandFuture {
    Box::pin(async move {
        let input: RouteInput = call.input()?;
        let user_id = call.user.id;
        let (ticket, from) = team_ticket(user_id, input.ticket_id).await?;
        routing::check_route(from.id, input.to_space_id).map_err(refused)?;
        let to = require_visible(user_id, input.to_space_id).await?;
        if !super::is_on_in(to.id).await? {
            return Err(laravel::abort_with(404, "no visible space with tickets"));
        }
        let tree = crate::org::load_tree().await?;
        let actor = crate::roles::actor(user_id).await?;
        for team in [from.team_id, to.team_id] {
            actor
                .require(&tree, TICKETS_ROUTE, team)
                .map_err(|error| crate::roles::refused(&error))?;
        }
        let (id, from_id, to_id) = (to_i64(ticket.id)?, to_i64(from.id)?, to_i64(to.id)?);
        let now = laravel::now().timestamp();
        let floor = crate::spaces::class_of(&from)
            .max(crate::spaces::class_of(&to))
            .max(crate::references::classes::UNCLASSED)
            .to_string();
        let moved = db::transaction(async |tx| {
            let moved = db::query!(
                tx,
                "UPDATE tickets SET space_id = {to_id}, updated_at = {now} WHERE id = {id} AND space_id = {from_id}"
            )
            .statement()
            .await?
            .rows_affected();
            if moved == 1 {
                db::query!(tx, "DELETE FROM ticket_assignments WHERE ticket_id = {id}")
                    .statement()
                    .await?;
                // A lowering asked by the old team does not wait in the new
                // one; the request row first, in the same order as an approval.
                crate::references::lowering::supersede(ulb_bundle_tickets::rules::PREFIX, ticket.id).await?;
                // The class goes with the ticket: the new team's clearance
                // decides. It never sinks on the way: at least the class of
                // the space it leaves and of the one it enters (CLS-02.5).
                db::query!(
                    tx,
                    "INSERT INTO artifact_classes \
                        (artifact_prefix, artifact_number, space_id, class, default_class, created_at, updated_at) \
                     VALUES ('TK', {id}, {to_id}, {floor}, {floor}, {now}, {now}) \
                     ON CONFLICT (artifact_prefix, artifact_number) DO UPDATE SET \
                        space_id = EXCLUDED.space_id, \
                        class = GREATEST(artifact_classes.class, EXCLUDED.class), \
                        default_class = GREATEST(artifact_classes.default_class, EXCLUDED.default_class), \
                        updated_at = EXCLUDED.updated_at"
                )
                .statement()
                .await?;
            }
            Ok(moved == 1)
        })
        .await?;
        if !moved {
            return Err(laravel::abort_with(409, "Das Ticket wurde inzwischen verschoben."));
        }
        let ticket = Ticket::find(ticket.id).await?.ok_or_else(not_found)?;
        let desk = TicketDesk::query()
            .filter(TicketDesk::space_id.eq(to.id))
            .first()
            .await?;
        let mut view = assignment_view(&ticket, None);
        view["space"] = json!(to.name);
        view["desk"] = json!(desk.map(|desk| desk.name));
        Ok(view)
    })
}
