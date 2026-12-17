//! Objectives as artifacts with IDs `OKR-<id>` (#11 references): a badge
//! for every objective whose unit the viewer sees, nothing for the rest.
//! A work item or a wiki page that names `OKR-12` so shows what it serves.

use ulb_bundle_strategy_okr::PREFIX;
use ulb_core::InformationClass;

use super::{KEY, OkrObjective, Sight};
use crate::references::{ArtifactType, Badge, Lookup, ResolveFuture};

inventory::submit! {
    ArtifactType {
        prefix: PREFIX,
        bundle: KEY,
        label: "Ziel",
        class: InformationClass::V2,
        resolve,
    }
}

fn resolve(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        let sight = Sight::of(lookup.user_id).await?;
        let objectives = OkrObjective::query()
            .filter(OkrObjective::id.is_in(&lookup.numbers))
            .get()
            .await?;
        let objectives =
            crate::v4_flags::retain_visible(lookup.user_id, PREFIX, objectives, |objective| objective.id).await?;
        Ok(objectives
            .into_iter()
            .filter(|objective| sight.sees(objective.org_unit_id))
            .map(|objective| {
                (
                    objective.id,
                    Badge {
                        summary: format!("Ziel für {}", objective.period),
                        url: format!("/references/{PREFIX}-{}", objective.id),
                        title: objective.title,
                        class: InformationClass::V2,
                        space: None,
                    },
                )
            })
            .collect())
    })
}
