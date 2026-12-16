//! Services as artifacts with IDs `SV-<id>` (#11 references): the Service-ID
//! of the core data set (element 1.1). A badge for every service the viewer
//! may read, nothing for the rest.

use ulb_core::InformationClass;

use super::{KEY, PREFIX, readable_rows, summary};
use crate::references::{ArtifactType, Badge, Lookup, ResolveFuture};

inventory::submit! {
    ArtifactType {
        prefix: PREFIX,
        bundle: KEY,
        label: "Service",
        class: InformationClass::V2,
        resolve,
    }
}

fn resolve(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        let mut badges = Vec::new();
        for row in readable_rows(lookup.user_id).await? {
            if !lookup.numbers.contains(&row.id) {
                continue;
            }
            let summary = summary(&row).await?;
            badges.push((
                row.id,
                Badge {
                    title: summary.name,
                    summary: format!("Service, Phase {}, Status {}", summary.phase_label, summary.status),
                    url: format!("/services/{}", row.id),
                    class: InformationClass::V2,
                    space: None,
                },
            ));
        }
        Ok(badges)
    })
}
