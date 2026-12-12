//! Who wrote a ticket, for the four-eyes rule of the bundle `approvals`
//! (#44): its requester and every author of an entry (the request, an
//! answer, an internal note).

use std::collections::BTreeSet;

use ulb_bundle_tickets::rules::PREFIX;

use super::{KEY, Ticket, TicketEntry};
use crate::bundles::approvals::{WriterSource, WritersFuture};

inventory::submit! {
    WriterSource { prefix: PREFIX, bundle: KEY, writers }
}

fn writers(number: u64) -> WritersFuture {
    Box::pin(async move {
        let mut writers = BTreeSet::new();
        if let Some(ticket) = Ticket::find(number).await? {
            writers.extend(ticket.requester_id);
        }
        let entries = TicketEntry::query()
            .filter(TicketEntry::ticket_id.eq(number))
            .get()
            .await?;
        writers.extend(entries.iter().filter_map(|entry| entry.author_id));
        Ok(writers)
    })
}
