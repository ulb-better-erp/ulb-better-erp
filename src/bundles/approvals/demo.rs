//! Demo set `approvals`: tickets name their parts by RACI, the role
//! "Leitung" approves them and its holders in Katalogdienste are informed
//! (#45), and the lead
//! of Abteilung 1.1 approved the demo ticket that its requester and the
//! team wrote (four-eyes rule), through the same functions as the
//! commands.

use ulb_bundle_approvals::{Method, Part};

use super::{ApprovalRule, KEY, approve, create, set_method, status};
use crate::identity::demo::{ADMIN, account};
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};
use crate::roles::{LEAD, Role};

/// The artifact type the demo rule names: tickets.
const TICKETS: &str = "TK";

/// The space whose leads are informed about every document (RACI's I).
const INFORMED: &str = "Katalogdienste";

/// The demo ticket the lead approves, and the lead.
const DEMO_APPROVAL: (&str, &str) = ("Titel doppelt im Katalog", "anna.weber@example.org");

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["core-identity", "core-org", "core-roles", "core-spaces", "tickets", "workflows"],
        description: "Tickets on RACI: role Leitung approves them (A) and is informed in Katalogdienste (I); the lead of \
            Abteilung 1.1 approved one ticket",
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
            create(admin.id, lead.id, Some(TICKETS), None, Part::Approve).await?;
        }
        // RACI (#45): tickets name their parts by RACI; the team's lead is
        // informed about the tickets of Katalogdienste.
        set_method(admin.id, TICKETS, Method::Raci.key()).await?;
        let space = crate::spaces::Space::first_where(crate::spaces::Space::name.eq(INFORMED))
            .await?
            .ok_or_else(|| laravel::abort_with(500, format!("demo space `{}` is missing", INFORMED)))?;
        let informed = ApprovalRule::query()
            .filter(ApprovalRule::role_id.eq(lead.id))
            .get()
            .await?
            .iter()
            .any(|rule| rule.space_id == Some(space.id));
        if !informed {
            create(admin.id, lead.id, None, Some(space.id), Part::Inform).await?;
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
