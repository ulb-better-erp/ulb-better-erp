//! Tickets in the command palette and on the search page (#285): by
//! subject, those the caller may open as the page `/tickets/{ticket_id}`
//! decides (`role_of`): every ticket of a space the caller sees, and the
//! caller's own requests at any desk. Both conditions are in the query, so
//! hidden tickets never take the places of visible ones; newest first.

use super::KEY;
use super::models::Ticket;
use crate::models::User;
use crate::registry::search::{Access, CANDIDATES, Hit, HitsFuture, SearchSource};
use crate::spaces::Space;

/// How the caller may open a ticket of `space_id`: through the space, else
/// as its requester (the query admits nothing else).
fn access(seen: &[u64], space_id: u64) -> Access {
    if seen.contains(&space_id) {
        Access::Space
    } else {
        Access::Own
    }
}

fn find<'a>(user: &'a User, term: &'a str, seen: &'a [Space]) -> HitsFuture<'a> {
    Box::pin(async move {
        let spaces: Vec<u64> = seen.iter().map(|space| space.id).collect();
        let candidates = Ticket::query()
            .filter(
                Ticket::subject.contains(term) & (Ticket::space_id.is_in(&spaces) | Ticket::requester_id.eq(user.id)),
            )
            .order_by(Ticket::id.desc())
            .limit(CANDIDATES)
            .get()
            .await?;
        let candidates =
            crate::v4_flags::retain_visible(user.id, ulb_bundle_tickets::rules::PREFIX, candidates, |ticket| {
                ticket.id
            })
            .await?;
        let classes = crate::references::classes::classes_of(
            ulb_bundle_tickets::rules::PREFIX,
            &candidates.iter().map(|ticket| ticket.id).collect::<Vec<_>>(),
        )
        .await?;
        Ok(candidates
            .into_iter()
            .map(|ticket| Hit {
                class: classes.get(&ticket.id).map(|class| class.label()),
                href: format!("/tickets/{}", ticket.id),
                access: access(&spaces, ticket.space_id),
                title: ticket.subject,
                space: Some(ticket.space_id),
            })
            .collect())
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: "Anfragen", find } }
