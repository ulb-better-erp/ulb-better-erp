//! Tickets as artifacts with IDs `TK-<id>` (#11 references): a badge for
//! every ticket the viewer may see (its requester and everyone who sees
//! its space), nothing for the rest.

use ulb_bundle_tickets::rules::PREFIX;

use super::{KEY, Ticket, role_of};
use crate::references::classes::{BoolFuture, ClassedType, NumbersFuture, SpaceFuture, UNCLASSED, classes_of};
use crate::references::{ArtifactType, Badge, Lookup, ResolveFuture};

inventory::submit! {
    ArtifactType {
        prefix: PREFIX,
        bundle: KEY,
        label: "Ticket",
        class: crate::references::classes::CEILING,
        resolve,
    }
}

inventory::submit! {
    ClassedType { prefix: PREFIX, may_edit, space_of, in_space, reads_anyway, ceiling: ulb_core::InformationClass::V3 }
}

/// Whether `user_id` may handle ticket `number`: its team (the requester
/// writes, but does not classify).
fn may_edit(user_id: u64, number: u64) -> BoolFuture {
    Box::pin(async move {
        let (_, role) = super::visible_ticket(user_id, number).await?;
        Ok(role == super::Role::Team)
    })
}

/// The requester reads their own ticket whatever its class [V].
fn reads_anyway(user_id: u64, number: u64) -> BoolFuture {
    Box::pin(async move {
        Ok(Ticket::find(number)
            .await?
            .is_some_and(|ticket| ticket.requester_id == Some(user_id)))
    })
}

fn space_of(number: u64) -> SpaceFuture {
    Box::pin(async move { Ok(Ticket::find(number).await?.map(|ticket| ticket.space_id)) })
}

fn in_space(space_id: u64) -> NumbersFuture {
    Box::pin(async move {
        Ok(Ticket::query()
            .filter(Ticket::space_id.eq(space_id))
            .get()
            .await?
            .into_iter()
            .map(|ticket| ticket.id)
            .collect())
    })
}

fn resolve(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        let tickets = Ticket::query().filter(Ticket::id.is_in(&lookup.numbers)).get().await?;
        let classes = classes_of(PREFIX, &tickets.iter().map(|ticket| ticket.id).collect::<Vec<_>>()).await?;
        let mut badges = Vec::with_capacity(tickets.len());
        for ticket in tickets {
            if role_of(lookup.user_id, &ticket).await?.is_some() {
                badges.push((
                    ticket.id,
                    Badge {
                        title: ticket.subject.clone(),
                        summary: format!("Ticket, Status {}", ticket.status),
                        url: format!("/tickets/{}", ticket.id),
                        class: classes.get(&ticket.id).copied().unwrap_or(UNCLASSED),
                        // A switched-off space shows none of its tickets, also as a badge (T5, #265).
                        space: Some(ticket.space_id),
                    },
                ));
            }
        }
        Ok(badges)
    })
}
