//! Bundle `tickets` (#48, slice #49, TKT-01 to TKT-04, R3;
//! `okf/architecture/tickets.md`): the platform's own ticket store. The
//! pure rules (texts, the ticket ID and its mail tag, who sees which
//! author) are in the crate `ulb-bundle-tickets`; this module stores desks,
//! tickets and their entries, offers them as registry commands (REST and
//! MCP) and shows the pages.
//!
//! Who sees a ticket: everyone who sees its space (the service team and the
//! units above it, `spaces`) and its requester; nobody else (`404`). Who
//! opens or closes a space's desk: who holds `spaces.manage` for its team.
//! Who writes a request: every signed-in account, to an open desk.

mod approvals;
mod artifact;
mod category;
mod checklists;
mod classes;
mod commands;
mod demo;
mod feedback;
mod handling;
mod models;
mod page;
pub mod routing;
mod search;
mod text_blocks;

use laravel::model::create;
use serde_json::{Value, json};
use ulb_bundle_tickets::rules::{self, Entry, Side, TicketError};

pub use handling::set_sla_deadline;
pub use models::{Ticket, TicketDesk, TicketEntry, TicketTextBlock};

use crate::models::User;
use crate::references::classes as artifact_classes;
use crate::registry::BundleEntry;
use crate::spaces::Space;

/// The bundle's key.
pub const KEY: &str = "tickets";

inventory::submit! {
    BundleEntry {
        key: KEY,
        // work-items, mail-gateway and sla-workflows join with the slices
        // that use them (#49 mail intake, #50, #51); this slice needs none.
        depends_on: &[],
        description: "Own ticket store with desks per space, fed by the portal and mail (TKT-01)",
    }
}

/// Where a ticket came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channel {
    /// The portal page or the REST/MCP command.
    Portal,
    /// The mail intake (mail-gateway).
    Mail,
}

impl Channel {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Portal => "portal",
            Self::Mail => "mail",
        }
    }
}

/// Who asks: an account, or only a mail address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Requester {
    /// A signed-in account.
    Account(u64),
    /// A sender known only by address (mail intake).
    Email(String),
}

/// `422` with the rule's German text.
fn rejected(error: &TicketError) -> laravel::Error {
    laravel::abort_with(422, error.to_string())
}

/// `404` alike for an unknown ticket and one the caller may not see.
fn not_found() -> laravel::Error {
    laravel::abort_with(404, "no visible ticket")
}

/// The open desk of `space_id`, else `404`, so a closed desk and a missing
/// space answer alike.
///
/// # Errors
///
/// `404`, or a database error.
pub async fn open_desk(space_id: u64) -> laravel::Result<TicketDesk> {
    TicketDesk::query()
        .filter(TicketDesk::space_id.eq(space_id) & TicketDesk::open.eq(true))
        .first()
        .await?
        .ok_or_else(not_found)
}

/// The open desk `id` in a space where the bundle is on, else `404`.
///
/// # Errors
///
/// `404`, or a database error.
pub async fn open_desk_by_id(id: u64) -> laravel::Result<TicketDesk> {
    let desk = TicketDesk::find(id)
        .await?
        .filter(|desk| desk.open)
        .ok_or_else(not_found)?;
    if !is_on_in(desk.space_id).await? {
        return Err(not_found());
    }
    Ok(desk)
}

/// Opens a ticket in `space_id` with its first entry, the request. Other
/// parts of the platform (the mail intake, the barrier feedback of #240)
/// call this; the space's desk must be open.
///
/// # Errors
///
/// `404` for a closed desk, `422` for an empty or too long text, or a
/// database error.
pub async fn open_ticket(
    space_id: u64,
    requester: Requester,
    subject: &str,
    body: &str,
    channel: Channel,
) -> laravel::Result<Ticket> {
    open_ticket_classed(
        space_id,
        requester,
        subject,
        body,
        channel,
        &artifact_classes::Asked::default(),
    )
    .await
}

/// As [`open_ticket`], with the class asked for and the catalog service
/// the ticket names (CLS-02.2): none asked, the service's docs class or V2.
///
/// # Errors
///
/// As [`open_ticket`]; `422` for a class below the default or not
/// admitted here, or a service the catalog does not hold.
pub async fn open_ticket_classed(
    space_id: u64,
    requester: Requester,
    subject: &str,
    body: &str,
    channel: Channel,
    asked: &artifact_classes::Asked<'_>,
) -> laravel::Result<Ticket> {
    open_desk(space_id).await?;
    let space = Space::find(space_id).await?.ok_or_else(not_found)?;
    // Behind the MCP door a desk of a space above its clearance is no desk.
    if artifact_classes::beyond_door(crate::spaces::class_of(&space)) {
        return Err(not_found());
    }
    let class = artifact_classes::check(asked, crate::spaces::class_of(&space), ulb_core::InformationClass::V3).await?;
    let subject = rules::check_subject(subject).map_err(|error| rejected(&error))?;
    let body = rules::check_body(body).map_err(|error| rejected(&error))?;
    let (requester_id, requester_email) = match requester {
        Requester::Account(id) => (Some(id), None),
        Requester::Email(address) => (None, Some(address)),
    };
    let text = format!("{subject}\n{body}");
    // One transaction: a ticket never stands without its class (a V3
    // ticket must not read as V2 for a moment).
    laravel::db::transaction(async |_tx| {
        let ticket = create!(Ticket {
            space_id: space_id,
            requester_id: requester_id,
            requester_email: requester_email,
            subject: subject,
            channel: channel.as_str(),
            status: "new"
        })
        .await?;
        create!(TicketEntry {
            ticket_id: ticket.id,
            side: Side::Requester.as_str(),
            author_id: requester_id,
            body: body,
            internal: false
        })
        .await?;
        artifact_classes::store(rules::PREFIX, ticket.id, space_id, &class).await?;
        crate::references::personal_data::propose(rules::PREFIX, ticket.id, space_id, &text).await?;
        Ok(ticket)
    })
    .await
}

/// How the caller stands to a ticket they may see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Sees the ticket's space: the service team or a unit above it.
    Team,
    /// Only the requester.
    Requester,
}

/// The caller's role for `ticket`, `None` when they may not see it: the
/// requester first, then who sees the space.
///
/// # Errors
///
/// A database error.
pub async fn role_of(user_id: u64, ticket: &Ticket) -> laravel::Result<Option<Role>> {
    // A team member who asks their own desk stays the requester of it.
    if ticket.requester_id == Some(user_id) {
        return Ok(Some(Role::Requester));
    }
    Ok(sees_space(user_id, ticket.space_id).await?.then_some(Role::Team))
}

/// Whether `user_id` sees the space `space_id`.
async fn sees_space(user_id: u64, space_id: u64) -> laravel::Result<bool> {
    match crate::spaces::require_visible(user_id, space_id).await {
        Ok(_) => Ok(true),
        Err(error) if error.status() == 404 => Ok(false),
        Err(error) => Err(error),
    }
}

/// The ticket `id` and the caller's role, `404` when it does not exist or
/// the caller may not see it.
///
/// # Errors
///
/// `404`, or a database error.
pub async fn visible_ticket(user_id: u64, id: u64) -> laravel::Result<(Ticket, Role)> {
    let ticket = Ticket::find(id).await?.ok_or_else(not_found)?;
    let role = role_of(user_id, &ticket).await?.ok_or_else(not_found)?;
    crate::v4_flags::ensure_visible(user_id, ulb_bundle_tickets::rules::PREFIX, ticket.id).await?;
    Ok((ticket, role))
}

/// Names of the accounts, by id.
async fn names(mut ids: Vec<u64>) -> laravel::Result<Vec<(u64, String)>> {
    ids.sort_unstable();
    ids.dedup();
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    Ok(User::query()
        .filter(User::id.is_in(ids))
        .get()
        .await?
        .into_iter()
        .map(|user| (user.id, user.name))
        .collect())
}

fn name_of(names: &[(u64, String)], id: Option<u64>) -> Option<String> {
    let id = id?;
    names
        .iter()
        .find(|(known, _)| *known == id)
        .map(|(_, name)| name.clone())
}

/// Tickets as the interfaces show them: ID, subject, status, channel,
/// requester (the name of an account or the mail address), times.
async fn summaries(tickets: Vec<Ticket>) -> laravel::Result<Vec<Value>> {
    let names = names(tickets.iter().filter_map(|ticket| ticket.requester_id).collect()).await?;
    Ok(tickets.into_iter().map(|ticket| summary(&ticket, &names)).collect())
}

fn summary(ticket: &Ticket, names: &[(u64, String)]) -> Value {
    let (deadline, overdue) = handling::deadline_view(ticket);
    json!({
        "id": ticket.id,
        "ref": rules::ticket_id(ticket.id),
        "space_id": ticket.space_id,
        "subject": ticket.subject,
        "status": ticket.status,
        "channel": ticket.channel,
        "requester": {
            "id": ticket.requester_id,
            "name": name_of(names, ticket.requester_id),
            "email": ticket.requester_email,
        },
        "created_at": ticket.created_at.to_string(),
        "deadline": deadline,
        "overdue": overdue,
        "category_id": ticket.category_id,
    })
}

/// The newest `limit` tickets matching `filter` below id `before`, newest
/// first, and whether older ones exist.
async fn page_of(
    user_id: u64,
    filter: laravel::db::Condition,
    limit: usize,
    before: Option<u64>,
) -> laravel::Result<Value> {
    let below = before.unwrap_or(MAX_ID).min(MAX_ID);
    let mut rows = Ticket::query()
        .filter(filter & Ticket::id.lt(below))
        .order_by(Ticket::id.desc())
        .limit(u64::try_from(limit + 1).unwrap_or(u64::MAX))
        .get()
        .await?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let rows = crate::v4_flags::retain_visible(user_id, ulb_bundle_tickets::rules::PREFIX, rows, |row| row.id).await?;
    let classes =
        artifact_classes::classes_of(rules::PREFIX, &rows.iter().map(|row| row.id).collect::<Vec<_>>()).await?;
    let mut tickets = summaries(rows).await?;
    for ticket in &mut tickets {
        let class = ticket["id"].as_u64().and_then(|id| classes.get(&id).copied());
        ticket["class"] = json!(class.unwrap_or(artifact_classes::UNCLASSED).label());
    }
    Ok(json!({ "tickets": tickets, "more": more }))
}

/// The largest id PostgreSQL's `bigint` holds; `before` beyond it means "all".
const MAX_ID: u64 = i64::MAX.unsigned_abs();

/// The tickets of a space for its team, newest first.
///
/// # Errors
///
/// A database error.
pub async fn space_page(user_id: u64, space: &Space, limit: usize, before: Option<u64>) -> laravel::Result<Value> {
    page_of(user_id, Ticket::space_id.eq(space.id), limit, before).await
}

/// The spaces where the bundle is off, by its own switch or one of a
/// bundle it depends on (the instance switch refuses every call before
/// this runs).
///
/// # Errors
///
/// A database error.
pub async fn switched_off_spaces() -> laravel::Result<Vec<u64>> {
    let switches = crate::registry::all_switches().await?;
    let mut spaces: Vec<u64> = switches
        .iter()
        .map(|switch| switch.space)
        .filter(|space| *space != ulb_core::registry::INSTANCE)
        .collect();
    spaces.sort_unstable();
    spaces.dedup();
    Ok(spaces
        .into_iter()
        .filter(|space| !ulb_core::registry::is_on(KEY, Some(*space), &switches, &crate::registry::depends_on))
        .collect())
}

/// Whether the bundle is on for `space_id` (instance and space).
///
/// # Errors
///
/// A database error.
pub async fn is_on_in(space_id: u64) -> laravel::Result<bool> {
    Ok(ulb_core::registry::is_on(
        KEY,
        Some(space_id),
        &crate::registry::all_switches().await?,
        &crate::registry::depends_on,
    ))
}

/// The caller's own requests, newest first, with each desk's name; none
/// from a space where the bundle is off.
///
/// # Errors
///
/// A database error.
pub async fn own_page(user_id: u64, limit: usize, before: Option<u64>) -> laravel::Result<Value> {
    let off = switched_off_spaces().await?;
    let mut filter = Ticket::requester_id.eq(user_id);
    if !off.is_empty() {
        filter &= Ticket::space_id.is_not_in(off);
    }
    let mut page = page_of(user_id, filter, limit, before).await?;
    let spaces: Vec<u64> = page["tickets"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|ticket| ticket["space_id"].as_u64())
        .collect();
    let desks = if spaces.is_empty() {
        Vec::new()
    } else {
        TicketDesk::query()
            .filter(TicketDesk::space_id.is_in(spaces))
            .get()
            .await?
    };
    for ticket in page["tickets"].as_array_mut().into_iter().flatten() {
        handling::hide_deadline(ticket);
        let desk = desks
            .iter()
            .find(|desk| Some(desk.space_id) == ticket["space_id"].as_u64());
        ticket["desk"] = json!(desk.map(|desk| desk.name.as_str()));
    }
    Ok(page)
}

/// The ticket with its entries, oldest first, as `user_id` may read it:
/// team authors stay hidden from who may not see the persons of the
/// space's team (RCH-02); internal notes and the deadline are the team's
/// only (#50).
///
/// # Errors
///
/// A database error.
pub async fn detail(user_id: u64, ticket: &Ticket, role: Role) -> laravel::Result<Value> {
    let rows = TicketEntry::query()
        .filter(TicketEntry::ticket_id.eq(ticket.id))
        .order_by(TicketEntry::id)
        .get()
        .await?;
    let mut ids: Vec<u64> = rows.iter().filter_map(|row| row.author_id).collect();
    ids.extend(ticket.requester_id);
    let names = names(ids).await?;
    let mut entries: Vec<Entry> = rows
        .into_iter()
        .filter(|row| handling::reads(role, row))
        .map(|row| Entry {
            id: row.id,
            side: Side::parse(&row.side),
            author_id: row.author_id,
            author: name_of(&names, row.author_id),
            body: row.body,
            internal: row.internal,
            at: row.created_at.to_string(),
        })
        .collect();
    let space = Space::find(ticket.space_id).await?.ok_or_else(not_found)?;
    let sees_persons = crate::org::sees_persons_in(user_id, Some(space.team_id)).await?;
    rules::hide_team_authors(entries.iter_mut(), user_id, sees_persons);
    let desk = TicketDesk::query()
        .filter(TicketDesk::space_id.eq(ticket.space_id))
        .first()
        .await?;
    let mut view = summary(ticket, &names);
    view["desk"] = json!(desk.map(|desk| desk.name));
    view["role"] = json!(match role {
        Role::Team => "team",
        Role::Requester => "requester",
    });
    if role == Role::Requester {
        handling::hide_deadline(&mut view);
        // The category steers the team's flow and deadline, not the requester's [V].
        if let Some(object) = view.as_object_mut() {
            object.remove("category_id");
        }
    } else {
        view["category"] = category::view(ticket).await?;
    }
    view["entries"] = crate::registry::to_json(entries)?;
    view["class"] = json!(artifact_classes::view(rules::PREFIX, ticket.id).await?);
    if role == Role::Requester {
        // The check reads the team's internal notes too: what it found is
        // the team's to see (CLS-02.8).
        view["class"]["proposal"] = Value::Null;
    }
    Ok(view)
}

/// Adds an entry by `author_id` on `side`.
///
/// # Errors
///
/// `422` for an empty or too long text, or a database error.
pub async fn add_entry(ticket: &Ticket, side: Side, author_id: u64, body: &str) -> laravel::Result<TicketEntry> {
    let body = rules::check_body(body).map_err(|error| rejected(&error))?;
    // The entry and what the check finds in it, together.
    laravel::db::transaction(async |_| {
        crate::references::personal_data::propose_added(rules::PREFIX, ticket.id, ticket.space_id, &body).await?;
        create!(TicketEntry {
            ticket_id: ticket.id,
            side: side.as_str(),
            author_id: Some(author_id),
            body: body.clone(),
            internal: false
        })
        .await
    })
    .await
}

/// The open desks a requester can write to: open, and the bundle on for
/// their space; sorted by name.
///
/// # Errors
///
/// A database error.
pub async fn open_desks() -> laravel::Result<Vec<TicketDesk>> {
    let switches = crate::registry::all_switches().await?;
    let mut desks: Vec<TicketDesk> = TicketDesk::query()
        .filter(TicketDesk::open.eq(true))
        .get()
        .await?
        .into_iter()
        .filter(|desk| ulb_core::registry::is_on(KEY, Some(desk.space_id), &switches, &crate::registry::depends_on))
        .collect();
    // Behind the MCP door the desks of spaces above its clearance are left out.
    let secret: Vec<u64> = Space::query()
        .filter(Space::class.eq("V3"))
        .get()
        .await?
        .into_iter()
        .filter(|space| artifact_classes::beyond_door(crate::spaces::class_of(space)))
        .map(|space| space.id)
        .collect();
    desks.retain(|desk| !secret.contains(&desk.space_id));
    desks.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
    Ok(desks)
}
