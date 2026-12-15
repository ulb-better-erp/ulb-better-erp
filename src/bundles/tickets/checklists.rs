//! Checklists on tickets (#391, WI-07): tickets join the checklists of the
//! bundle `work-items` as a [`ChecklistHost`]. Only the service team keeps
//! and reads a ticket's checklist; for its requester it does not exist
//! (`404`), like the internal notes.

use ulb_bundle_tickets::rules::PREFIX;
use ulb_core::reference::RefId;

use super::{Role, Ticket, visible_ticket};
use crate::bundles::work_items::checklists::{Access, AccessFuture, ChecklistHost, ChecklistView, view};
use crate::models::User;

inventory::submit! { ChecklistHost { prefix: PREFIX, access: ticket_access } }

fn ticket_access(user: &User, number: u64) -> AccessFuture<'_> {
    Box::pin(async move {
        let (ticket, role) = visible_ticket(user.id, number).await?;
        laravel::abort_unless(role == Role::Team, 404)?;
        Ok(Access {
            space: Some(ticket.space_id),
            write: true,
        })
    })
}

/// The checklist of `ticket` for its page; `None` for the requester and
/// while the bundle `work-items` is off in the ticket's space.
///
/// # Errors
///
/// A database error.
pub async fn of_ticket(ticket: &Ticket, role: Role) -> laravel::Result<Option<ChecklistView>> {
    let key = crate::bundles::work_items::KEY;
    if role != Role::Team || !crate::bundles::work_items::is_on_in(key, ticket.space_id).await? {
        return Ok(None);
    }
    let id = RefId::new(PREFIX, ticket.id).map_err(|error| laravel::abort_with(500, error.to_string()))?;
    Ok(Some(view(&id, true).await?))
}
