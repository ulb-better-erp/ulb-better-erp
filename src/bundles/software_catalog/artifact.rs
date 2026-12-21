//! Catalog entities as artifacts with IDs `CE-<id>` (#833 history): the
//! number is `catalog_entities.id`. The ID stays while the catalog holds the
//! entity; removed and read again it gets a new ID, and the old history is
//! no longer readable. A badge for every entity the zone admits, nothing for
//! the rest; the answer is then the one for an ID that does not exist.

use ulb_bundle_software_catalog::{self as rules, view};
use ulb_core::InformationClass;

use super::search::encode;
use super::{CatalogEntity, KEY, PREFIX, meta};
use crate::references::{ArtifactType, Badge, Lookup, ResolveFuture};

inventory::submit! {
    ArtifactType {
        prefix: PREFIX,
        bundle: KEY,
        label: "Katalogeintrag",
        // The highest class an entry can have here (boot refuses a type the
        // zone does not admit, so V3 only where it does); each badge carries
        // its own class.
        class: InformationClass::V2,
        resolve,
    }
}

fn resolve(lookup: Lookup) -> ResolveFuture {
    Box::pin(async move {
        // Only the looked-up rows, not the whole catalog.
        let rows = CatalogEntity::query()
            .filter(CatalogEntity::id.is_in(&lookup.numbers))
            .get()
            .await?;
        let values = meta::all_values().await?;
        let mut badges = Vec::new();
        for row in rows {
            // The zone admits an entry by its class (V3 code is not shown in zone N).
            let stored = values.get(&row.entity_ref);
            if !meta::admitted(stored) {
                continue;
            }
            // A row the rules refuse now (stored under older rules) is left out.
            let Ok(entity) = rules::entity::read(&row.document.0) else {
                continue;
            };
            let summary = view::summary(&entity);
            let class = meta::class_for(stored.unwrap_or(&Default::default()), rules::meta::Governs::Entry);
            badges.push((
                row.id,
                Badge {
                    url: format!(
                        "/catalog/{}/{}/{}",
                        encode(&summary.kind),
                        encode(&summary.namespace),
                        encode(&summary.name)
                    ),
                    summary: format!("Katalogeintrag, {}", summary.kind_label),
                    title: summary.title,
                    class,
                    space: None,
                },
            ));
        }
        Ok(badges)
    })
}
