//! Demo set `approvals`: the role "Leitung" approves tickets, and the lead
//! of Abteilung 1.1 approved the demo ticket that its requester and the
//! team wrote (four-eyes rule), through the same functions as the
//! commands.

use super::{ApprovalRule, KEY, approve, create, status};
use crate::identity::demo::{ADMIN, account};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::roles::{LEAD, Role};

/// The artifact type the demo rule names: tickets.
const TICKETS: &str = "TK";

/// The demo ticket the lead approves, and the lead.
const DEMO_APPROVAL: (&str, &str) = ("Titel doppelt im Katalog", "anna.weber@example.org");

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-org", "core-roles", "tickets", "workflows"],
        description: "Rule: role Leitung approves tickets; the lead of Abteilung 1.1 approved one ticket",
        seed: seed_approvals,
    }
}

fn seed_approvals(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let admin = account(ADMIN).await?;
        let lead = Role::first_where(Role::name.eq(LEAD))
            .await?
            .ok_or_else(|| laravel::abort_with(500, "demo role Leitung is missing"))?;
        let exists = ApprovalRule::query()
            .filter(ApprovalRule::role_id.eq(lead.id))
            .get()
            .await?
            .iter()
            .any(|rule| rule.artifact_type.as_deref() == Some(TICKETS) && rule.space_id.is_none());
        if !exists {
            create(admin.id, lead.id, Some(TICKETS), None).await?;
        }
        let (subject, approver) = DEMO_APPROVAL;
        let ticket = crate::bundles::tickets::Ticket::first_where(crate::bundles::tickets::Ticket::subject.eq(subject))
            .await?
            .ok_or_else(|| laravel::abort_with(500, format!("demo ticket `{subject}` is missing")))?;
        let artifact = format!("{TICKETS}-{}", ticket.id);
        let approver = account(approver).await?;
        if status(approver.id, &artifact).await?.may_approve {
            approve(approver.id, &artifact).await?;
        }
        Ok(())
    })
}
