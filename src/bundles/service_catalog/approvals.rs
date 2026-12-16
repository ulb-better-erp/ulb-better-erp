//! Decision points as approvals (#91, SVC-04, ANF-06): a ready draft
//! `SV-<id>` is approved by the rules of the approvals bundle for type `SV`
//! (DACI for decision points); whoever wrote the draft never approves it.
//! The last approval moves the draft to its next phase, whichever door it
//! came through. Roles count where the team that looks after the service
//! sits (`OwnedType`).

use std::collections::BTreeSet;

use super::{KEY, PREFIX, Service, ServiceWriter, advance};
use crate::bundles::approvals::{ApprovedFuture, OnApproved, WriterSource, WritersFuture};

inventory::submit! {
    WriterSource { prefix: PREFIX, bundle: KEY, writers }
}

inventory::submit! {
    OnApproved { prefix: PREFIX, bundle: KEY, run: approved }
}

inventory::submit! {
    crate::events::log::owners::OwnedType {
        prefix: PREFIX,
        owner: |number| Box::pin(async move { Ok(Service::find(number).await?.map(|row| row.owner_unit_id)) }),
    }
}

fn writers(number: u64) -> WritersFuture {
    Box::pin(async move {
        Ok(ServiceWriter::query()
            .filter(ServiceWriter::service_id.eq(number))
            .pluck(ServiceWriter::user_id)
            .await?
            .into_iter()
            .collect::<BTreeSet<u64>>())
    })
}

fn approved(number: u64) -> ApprovedFuture {
    Box::pin(advance(number))
}
