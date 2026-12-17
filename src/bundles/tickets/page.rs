//! The tickets' pages: the requester's portal `/tickets` (open desks, a
//! request form, the own requests), the team's queue of a space
//! `/tickets/spaces/{space_id}` (desk settings, tickets) and one ticket
//! `/tickets/{ticket_id}`. Each reads with the same functions as the
//! commands, so page and REST/MCP show the same.

use std::collections::BTreeMap;

use laravel::auth::Authenticate;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};
use ulb_bundle_tickets::rules::{DEFAULT_PAGE, MAX_BODY_CHARS, MAX_DESK_NAME_CHARS, MAX_SUBJECT_CHARS};

use super::{KEY, TicketDesk, commands::ticket_space, detail, open_desks, own_page, space_page, visible_ticket};
use crate::models::User;
use crate::registry::{NavEntry, SpaceOf, ViewParam, Views};
use crate::spaces::SpaceSlot;
use crate::spaces::{SPACES_MANAGE, require_visible};

inventory::submit! {
    NavEntry { bundle: KEY, path: "/tickets", label: "Anfragen", icon: "inbox" }
}

inventory::submit! {
    SpaceSlot { slot: ulb_core::space::Slot::Desk, bundle: KEY, path: "/tickets/spaces/{space_id}" }
}

inventory::submit! {
    Views {
        bundle: KEY,
        prefix: "/tickets",
        routes: |route| {
            route.middleware(Authenticate).group(|route| {
                route.get("/", portal);
                route.get("/spaces/{space_id}", queue);
                route.get("/{ticket_id}", show);
            });
        },
        params: &[ViewParam { name: "ticket_id", space: SpaceOf::Object(ticket_space) }],
    }
}

fn limits() -> Value {
    json!({ "subject": MAX_SUBJECT_CHARS, "body": MAX_BODY_CHARS, "desk_name": MAX_DESK_NAME_CHARS })
}

fn id_param(params: &BTreeMap<String, String>, name: &str) -> laravel::Result<u64> {
    params.get(name).and_then(|raw| raw.parse().ok()).or_abort(404)
}

/// `GET /tickets`: the portal of every signed-in account.
async fn portal(Authenticated(user): Authenticated<User>) -> laravel::Result<Page> {
    let desks: Vec<Value> = open_desks()
        .await?
        .iter()
        .map(|desk| json!({ "id": desk.id, "name": desk.name }))
        .collect();
    let mine = own_page(user.id, DEFAULT_PAGE, None).await?;
    Ok(inertia::render(
        "tickets/Index",
        props! { desks => desks, mine => mine, limits => limits() },
    ))
}

/// `GET /tickets/spaces/{space_id}`: the queue of a space for who sees it;
/// `404` for anyone else.
async fn queue(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let space = require_visible(user.id, id_param(&params, "space_id")?).await?;
    let page = space_page(user.id, &space, DEFAULT_PAGE, None).await?;
    let desk = TicketDesk::query()
        .filter(TicketDesk::space_id.eq(space.id))
        .first()
        .await?;
    let tree = crate::org::load_tree().await?;
    let manages = crate::roles::actor(user.id)
        .await?
        .require(&tree, SPACES_MANAGE, space.team_id)
        .is_ok();
    Ok(inertia::render(
        "tickets/Queue",
        props! {
            space => json!({ "id": space.id, "name": space.name }),
            desk => desk.map(|desk| json!({ "id": desk.id, "name": desk.name, "open": desk.open })),
            manages => manages,
            page => page,
            limits => limits(),
        },
    ))
}

/// `GET /tickets/{ticket_id}`: one ticket for its requester and the team.
async fn show(
    Authenticated(user): Authenticated<User>,
    Params(params): Params<BTreeMap<String, String>>,
) -> laravel::Result<Page> {
    let (ticket, role) = visible_ticket(user.id, id_param(&params, "ticket_id")?).await?;
    let view = detail(user.id, &ticket, role).await?;
    // The team's tools (#50): text blocks of the space and the statuses.
    let text_blocks = if role == super::Role::Team {
        super::text_blocks::titles(ticket.space_id).await?
    } else {
        Vec::new()
    };
    // The team's checklist (#391); the requester gets none.
    let checklist = super::checklists::of_ticket(&ticket, role).await?;
    // Artifacts linked to it, such as the work items made from it (WI-06).
    let linked = crate::references::links_of(user.id, &format!("{}-{}", ulb_bundle_tickets::rules::PREFIX, ticket.id))
        .await?
        .map(|(_, links)| links)
        .unwrap_or_default();
    Ok(inertia::render(
        "tickets/Show",
        props! {
            ticket => view,
            checklist => checklist,
            linked => linked,
            limits => limits(),
            text_blocks => text_blocks,
            statuses => ulb_bundle_tickets::handling::status_values(),
        },
    ))
}
