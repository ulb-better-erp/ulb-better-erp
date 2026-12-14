//! Tickets in the command palette and on the search page (#285): by
//! subject, only those the caller may open (`visible_ticket`, the check of
//! the page `/tickets/{ticket_id}`: the team, or the requester).

use super::models::Ticket;
use super::{KEY, visible_ticket};
use crate::models::User;
use crate::registry::search::{CANDIDATES, Hit, HitsFuture, SearchSource};

fn find<'a>(user: &'a User, term: &'a str) -> HitsFuture<'a> {
    Box::pin(async move {
        let candidates = Ticket::query()
            .filter(Ticket::subject.contains(term))
            .order_by(Ticket::id)
            .limit(CANDIDATES)
            .get()
            .await?;
        let mut hits = Vec::new();
        for ticket in candidates {
            if visible_ticket(user.id, ticket.id).await.is_ok() {
                hits.push(Hit {
                    href: format!("/tickets/{}", ticket.id),
                    title: ticket.subject,
                    space: Some(ticket.space_id),
                });
            }
        }
        Ok(hits)
    })
}

inventory::submit! { SearchSource { bundle: KEY, group: "Anfragen", find } }
