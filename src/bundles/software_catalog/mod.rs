//! Bundle `software-catalog` (#335, first slice #336; CAT-02, CAT-05): the
//! department's software in Backstage's descriptor format
//! (`okf/architecture/software-catalog.md`).
//!
//! The rules (YAML with limits, validation, references, relations, what a
//! page shows) are in the crate `ulb_bundle_software_catalog`; this module
//! stores the entities per source and reads them back:
//!
//! * **See the catalog:** everyone signed in; it is intranet data (V2) and
//!   names teams, not accounts. Classes per entity come with #338.
//! * **Change it:** no door yet; entities come from the demo set and, with
//!   #337, from the `catalog-info.yaml` of GitLab repositories.

mod commands;
mod demo;
mod models;
mod page;

use std::collections::BTreeSet;

use laravel::db;
use ulb_bundle_software_catalog::view::{self, Detail, Facets, Filter, Summary};
use ulb_bundle_software_catalog::{self as rules, Entity, EntityRef};
use ulb_core::{Classified, InformationClass};

pub use models::CatalogEntity;

use crate::registry::BundleEntry;

/// The bundle's key.
pub const KEY: &str = rules::KEY;

inventory::submit! {
    BundleEntry {
        key: KEY,
        depends_on: &["gitlab-sync"],
        description: "Software catalog in Backstage's catalog-info.yaml format: services, APIs, resources and their \
            dependencies (CAT-02, CAT-05).",
    }
}

/// Descriptions of the department's software: intranet data [D]. A
/// repository of class V3 is not read in zone N (#337, #338).
impl Classified for CatalogEntity {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Every stored entity, as the rules read it. A row the rules refuse now
/// (stored under older rules) is left out, never shown half.
///
/// # Errors
///
/// A database error.
pub async fn entities() -> laravel::Result<Vec<Entity>> {
    let rows = CatalogEntity::query().get().await?;
    Ok(rows
        .iter()
        .filter_map(|row| rules::entity::read(&row.document.0).ok())
        .collect())
}

/// The list as the page and `software_catalog.index` show it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Listing {
    pub entities: Vec<Summary>,
    pub facets: Facets,
    pub total: usize,
}

/// The entities that pass `filter`, with the values the filters offer.
///
/// # Errors
///
/// A database error.
pub async fn listing(filter: &Filter) -> laravel::Result<Listing> {
    let all = entities().await?;
    Ok(Listing {
        entities: view::list(&all, filter),
        facets: view::facets(&all),
        total: all.len(),
    })
}

/// The entity `kind:namespace/name` with its relations; `404` when the
/// catalog does not hold it.
///
/// # Errors
///
/// `404`; a database error.
pub async fn detail(kind: &str, namespace: &str, name: &str) -> laravel::Result<Detail> {
    let wanted = EntityRef {
        kind: kind.to_lowercase(),
        namespace: namespace.to_lowercase(),
        name: name.to_lowercase(),
    };
    let all = entities().await?;
    let entity = all
        .iter()
        .find(|entity| entity.reference == wanted)
        .ok_or_else(|| laravel::abort(404))?;
    Ok(view::detail(entity, &all))
}

/// What storing a source changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Stored {
    /// References stored or updated.
    pub stored: Vec<String>,
    /// References another source already holds: left as they are
    /// (Backstage's conflict rule: the first stays).
    pub conflicts: Vec<String>,
    /// References of the source that its new content no longer holds.
    pub removed: Vec<String>,
}

/// Makes `entities` the content of `source`: new ones are stored, known
/// ones of the same source updated, the source's others removed. One
/// statement per entity (`ON CONFLICT`), so two runs at once cannot store
/// one reference twice.
///
/// # Errors
///
/// A database error.
pub async fn store_source(source: &str, entities: &[Entity]) -> laravel::Result<Stored> {
    db::transaction(async |_tx| {
        let mut stored = Stored::default();
        let mut kept = BTreeSet::new();
        for entity in entities {
            let reference = entity.reference.to_string();
            if !kept.insert(reference.clone()) {
                stored.conflicts.push(reference);
                continue;
            }
            let (kind, now) = (entity.reference.kind.clone(), laravel::now().timestamp());
            let json =
                serde_json::to_string(&entity.document).map_err(|error| laravel::abort_with(500, error.to_string()))?;
            let id: Option<i64> = db::query!(
                "INSERT INTO catalog_entities (entity_ref, kind, document, source, created_at, updated_at)
                 VALUES ({reference}, {kind}, CAST({json} AS jsonb), {source}, {now}, {now})
                 ON CONFLICT (entity_ref) DO UPDATE SET kind = EXCLUDED.kind, document = EXCLUDED.document,
                     updated_at = EXCLUDED.updated_at
                 WHERE catalog_entities.source = EXCLUDED.source
                 RETURNING id"
            )
            .scalar()
            .await?;
            if id.is_some() {
                stored.stored.push(reference);
            } else {
                kept.remove(&reference);
                stored.conflicts.push(reference);
            }
        }
        let old = CatalogEntity::query()
            .filter(CatalogEntity::source.eq(source))
            .get()
            .await?;
        for row in old.into_iter().filter(|row| !kept.contains(&row.entity_ref)) {
            CatalogEntity::query()
                .filter(CatalogEntity::id.eq(row.id))
                .delete()
                .await?;
            stored.removed.push(row.entity_ref);
        }
        Ok(stored)
    })
    .await
}
