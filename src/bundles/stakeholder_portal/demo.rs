//! Demo set `stakeholder-portal`: on the released requirement "Merkliste
//! exportieren" (demo set `requirements`) its writer names a member of the team
//! as product owner and the submitter of "Fernleihe im Konto anzeigen" as
//! stakeholder, so both find it on their page. Through the same function
//! as the command.

use super::KEY;
use crate::bundles::requirements::parties::{is_party, update};
use crate::bundles::requirements::{Requirement, RequirementSubmission};
use crate::identity::demo::account;
use crate::registry::demo::{DemoContext, DemoFuture, DemoSet};

inventory::submit! {
    DemoSet {
        key: KEY,
        depends_on: &["requirements"],
        description: "The requirement \"Merkliste exportieren\" names a product owner and a stakeholder, so both see it \
            on their page",
        seed: seed_parties,
    }
}

const WRITER: &str = "ben.schulz@example.org";
const PRODUCT_OWNER: &str = "clara.hoffmann@example.org";
const REQUIREMENT: &str = "Merkliste exportieren";
const SUBMITTED: &str = "Fernleihe im Konto anzeigen";

fn seed_parties(_: &DemoContext) -> DemoFuture<'_> {
    Box::pin(async {
        let Some(requirement) = Requirement::first_where(Requirement::title.eq(REQUIREMENT)).await? else {
            return Err(laravel::abort_with(
                500,
                "demo requirement Merkliste exportieren is missing",
            ));
        };
        let owner = account(PRODUCT_OWNER).await?;
        if is_party(owner.id, requirement.id).await? {
            return Ok(());
        }
        // The submitter of another requirement of the space: a person from
        // outside the team the writer may name.
        let Some(submitted) = Requirement::first_where(Requirement::title.eq(SUBMITTED)).await? else {
            return Err(laravel::abort_with(
                500,
                "demo requirement Fernleihe im Konto anzeigen is missing",
            ));
        };
        let stakeholders: Vec<u64> = RequirementSubmission::query()
            .filter(RequirementSubmission::requirement_id.eq(submitted.id))
            .pluck(RequirementSubmission::submitted_by)
            .await?;
        let writer = account(WRITER).await?;
        update(writer.id, requirement.id, &stakeholders, Some(owner.id)).await?;
        Ok(())
    })
}
