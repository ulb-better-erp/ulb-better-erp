//! Feedback of a workflow transition to the requester (#39, TKT-06): a
//! ticket that runs on a workflow gets the transition's feedback text as
//! the team's answer, which the requester reads on the portal, and as a
//! mail to the requester's address through the mail gateway when that
//! bundle is on and has SMTP (optional integration). The answer is never
//! internal, so it follows the same rule as every answer the requester
//! reads (`handling::reads_entry`).

use laravel::model::create;
use ulb_bundle_tickets::rules::{self, PREFIX, Side};

use super::{KEY, Ticket, TicketEntry};
use crate::bundles::workflows::{FeedbackCall, FeedbackSink, HookFuture};
use crate::models::User;

inventory::submit! {
    FeedbackSink { prefix: PREFIX, bundle: KEY, run }
}

fn run(call: FeedbackCall) -> HookFuture {
    Box::pin(async move { deliver(&call).await })
}

/// Stores the feedback as the team's answer on the ticket and mails it to
/// the requester; a ticket that is gone is skipped.
///
/// # Errors
///
/// `422` for a text the ticket rules refuse; a database error.
pub async fn deliver(call: &FeedbackCall) -> laravel::Result<()> {
    let Some(number) = call
        .artifact
        .strip_prefix(PREFIX)
        .and_then(|rest| rest.strip_prefix('-'))
        .and_then(|number| number.parse::<u64>().ok())
    else {
        return Ok(());
    };
    let Some(ticket) = Ticket::find(number).await? else {
        return Ok(());
    };
    let body = rules::check_body(&call.text).map_err(|error| laravel::abort_with(422, error.to_string()))?;
    let entry = laravel::db::transaction(async |_| {
        crate::references::personal_data::propose_added(PREFIX, ticket.id, ticket.space_id, &body).await?;
        create!(TicketEntry {
            ticket_id: ticket.id,
            side: Side::Team.as_str(),
            author_id: Some(call.actor_id),
            body: body.clone(),
            internal: false
        })
        .await
    })
    .await?;
    let address = match (ticket.requester_id, &ticket.requester_email) {
        (_, Some(email)) => Some(email.clone()),
        (Some(id), None) => User::find(id).await?.map(|user| user.email),
        (None, None) => None,
    };
    // Mail is cleared up to V2: a V3 ticket (or one in a V3 space) is
    // answered in the platform only (CLS-02).
    let secret =
        crate::references::classes::mail_hides(ticket.requester_id.unwrap_or(0), rules::PREFIX, ticket.id).await?;
    if let Some(address) = address.filter(|_| !secret) {
        let subject = rules::tagged_subject(ticket.id, &ticket.subject);
        crate::bundles::mail_gateway::notify(&format!("ticket-feedback-{}", entry.id), &address, &subject, &body)
            .await?;
    }
    Ok(())
}
