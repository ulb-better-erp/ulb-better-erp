//! Bundle `software-catalog` (#335, first slice #336; CAT-02, CAT-05): the
//! department's software in Backstage's descriptor format
//! (`okf/architecture/software-catalog.md`).
//!
//! The rules (YAML with limits, validation, references, relations, what a
//! page shows) are in the crate `ulb_bundle_software_catalog`; this module
//! stores the entities per source and reads them back:
//!
//! * **See the catalog:** everyone signed in, within each entity's classes.
//! * **Change it:** no door yet; entities come from the demo set and from
//!   the `catalog-info.yaml` of the projects of linked teams in GitLab
//!   ([`sync`], #337). Each source has a row in `catalog_sources`: its
//!   state, what it refused, which references another source held first.

pub mod change;
mod commands;
pub mod data_class;
mod demo;
pub mod docs;
pub mod meta;
mod models;
mod page;
mod search;
pub mod sync;

use std::collections::BTreeSet;

use laravel::db;
use ulb_bundle_software_catalog::view::{self, Detail, Facets, Filter, Summary};
use ulb_bundle_software_catalog::{self as rules, Entity, EntityRef};
use ulb_core::{Classified, InformationClass};

pub use models::{CatalogChange, CatalogDocBlob, CatalogDocSite, CatalogEntity, CatalogEntityMeta, CatalogSource};

use crate::org::OrgUnit;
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

/// The extra information of an entity: intranet data like the entity;
/// stakeholders name accounts by id only, named to who sees them [D].
impl Classified for CatalogEntityMeta {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A change asked for and its merge request: intranet data like the
/// entity; who asked is an account id, named only to who sees them [D].
impl Classified for CatalogChange {
    const CLASS: InformationClass = InformationClass::V2;
}

/// What the catalog read of an entity's docs: intranet data like the
/// entity; a V3 repository's docs are only read in zone V3 [D].
impl Classified for CatalogDocSite {
    const CLASS: InformationClass = InformationClass::V2;
}

/// A page or picture of the docs, by blob id: as the docs site [D].
impl Classified for CatalogDocBlob {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Where entities were read and what the files refused: intranet data,
/// like the entities [D].
impl Classified for CatalogSource {
    const CLASS: InformationClass = InformationClass::V2;
}

/// Every stored entity this build's zone admits, as the rules read it. A
/// row the rules refuse now (stored under older rules) is left out, never
/// shown half; so is an entity whose class the zone does not admit (#338).
///
/// # Errors
///
/// A database error.
pub async fn entities() -> laravel::Result<Vec<Entity>> {
    let rows = CatalogEntity::query().get().await?;
    let values = meta::all_values().await?;
    Ok(rows
        .iter()
        .filter(|row| meta::admitted(values.get(&row.entity_ref)))
        .filter_map(|row| rules::entity::read(&row.document.0).ok())
        .collect())
}

/// The list as the page and `software_catalog.index` show it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Listing {
    pub entities: Vec<Listed>,
    pub facets: Facets,
    pub total: usize,
    /// Sources with something to say: not read, refused documents or
    /// references another source held first.
    pub sources: Vec<SourceView>,
}

/// One row of the list: the entity and how many of its connections are
/// suspended (#369).
#[derive(Debug, Clone, serde::Serialize)]
pub struct Listed {
    #[serde(flatten)]
    pub summary: Summary,
    pub suspended_connections: usize,
}

/// A source as the pages show it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SourceView {
    pub source: String,
    /// The project's path, such as `ulb/it/web/portal`.
    pub path: String,
    /// The project in GitLab.
    pub web_url: Option<String>,
    /// The team (organisation unit) whose project holds the file.
    pub team: Option<String>,
    /// `read`, `missing`, `broken` or `gone`.
    pub state: String,
    pub problem: Option<String>,
    pub refused: Vec<String>,
    pub conflicts: Vec<String>,
}

impl SourceView {
    /// `hidden`: the units hidden from the viewer; their name is not shown.
    async fn of(row: CatalogSource, hidden: &std::collections::BTreeSet<u64>) -> laravel::Result<Self> {
        let team = match row.org_unit_id {
            Some(id) if !hidden.contains(&id) => OrgUnit::find(id).await?.map(|unit| unit.name),
            _ => None,
        };
        Ok(Self {
            source: row.source,
            path: row.path,
            web_url: row.web_url.filter(|url| rules::entity::is_web_url(url)),
            team,
            state: row.state,
            problem: row.problem,
            refused: row.refused.0,
            conflicts: row.conflicts.0,
        })
    }

    fn has_news(&self) -> bool {
        self.state != sync::READ || !self.refused.is_empty() || !self.conflicts.is_empty()
    }
}

/// Every source, by path.
async fn sources(viewer_id: u64) -> laravel::Result<Vec<SourceView>> {
    let hidden = crate::org::hidden_by_flag(viewer_id).await?;
    let rows = CatalogSource::query().order_by(CatalogSource::path).get().await?;
    let mut views = Vec::with_capacity(rows.len());
    for row in rows {
        views.push(SourceView::of(row, &hidden).await?);
    }
    Ok(views)
}

/// The entities that pass `filter`, with the values the filters offer.
///
/// # Errors
///
/// A database error.
pub async fn listing(viewer_id: u64, filter: &Filter) -> laravel::Result<Listing> {
    let all = entities().await?;
    let suspended = crate::outbox::connections::links::suspended_counts().await?;
    Ok(Listing {
        entities: view::list(&all, filter)
            .into_iter()
            .map(|summary| Listed {
                suspended_connections: suspended.get(&summary.reference).copied().unwrap_or(0),
                summary,
            })
            .collect(),
        facets: view::facets(&all),
        total: all.len(),
        sources: sources(viewer_id)
            .await?
            .into_iter()
            .filter(SourceView::has_news)
            .collect(),
    })
}

/// One entity as its page shows it: the rules' detail, where it was read
/// and what that source says about it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub detail: Detail,
    /// The source it was read from, when the catalog keeps one.
    pub origin: Option<SourceView>,
    /// Whether its source no longer holds it (Backstage's orphan): the
    /// origin's state and problem say why.
    pub orphan: bool,
    /// Paths of the other sources that declare it too; they were not taken.
    pub conflicts_with: Vec<String>,
    /// The extra information (#338), persons named only to who sees them.
    pub meta: meta::MetaView,
    /// The latest changes asked for (#339), newest first.
    pub changes: Vec<change::ChangeView>,
    /// Whether the viewer may ask for a change (#339).
    pub may_change: bool,
    /// Whether the entity names docs (#340).
    pub has_docs: bool,
    /// Its links to connection kinds and their state (#369): `{kind,
    /// state, reason}`; a suspended one is a problem to the people who
    /// own the service.
    pub connections: Vec<serde_json::Value>,
}

/// The entity `kind:namespace/name` with its relations, its source and its
/// extra information as `viewer_id` sees them; `404` when the catalog does
/// not hold it (or the zone does not admit it).
///
/// # Errors
///
/// `404`; a database error.
pub async fn detail(viewer_id: u64, kind: &str, namespace: &str, name: &str) -> laravel::Result<Shown> {
    let (entity, all) = find(kind, namespace, name).await?;
    let reference = entity.reference.to_string();
    let row = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(reference.as_str())).await?;
    let source_row = match &row {
        Some(row) => CatalogSource::first_where(CatalogSource::source.eq(row.source.as_str())).await?,
        None => None,
    };
    let all_sources = sources(viewer_id).await?;
    let origin = row.and_then(|row| all_sources.iter().find(|source| source.source == row.source).cloned());
    Ok(Shown {
        detail: view::detail(&entity, &all),
        orphan: origin.as_ref().is_some_and(|origin| origin.state != sync::READ),
        conflicts_with: all_sources
            .iter()
            .filter(|source| source.conflicts.contains(&reference))
            .map(|source| source.path.clone())
            .collect(),
        origin,
        meta: meta::view(viewer_id, &reference, source_row.as_ref()).await?,
        changes: change::changes_of(&reference).await?,
        may_change: change::may_change(viewer_id, &reference, source_row.as_ref()).await?,
        has_docs: docs::has_docs(&entity) && meta::docs_admitted(&meta::values_of(&reference).await?),
        connections: crate::outbox::connections::links::of_service(&reference).await?,
    })
}

/// The entity `kind:namespace/name` and the whole catalog; `404` when the
/// catalog does not hold it.
///
/// # Errors
///
/// `404`; a database error.
pub async fn find(kind: &str, namespace: &str, name: &str) -> laravel::Result<(Entity, Vec<Entity>)> {
    let wanted = EntityRef {
        kind: kind.to_lowercase(),
        namespace: namespace.to_lowercase(),
        name: name.to_lowercase(),
    };
    let all = entities().await?;
    let entity = all
        .iter()
        .find(|entity| entity.reference == wanted)
        .cloned()
        .ok_or_else(|| laravel::abort(404))?;
    Ok((entity, all))
}

/// What an edit answers: the entity as shown, or that this zone no longer
/// shows it (its new class is not admitted here, such as V3 in zone N).
#[derive(Debug, Clone, serde::Serialize)]
#[serde(untagged)]
pub enum Updated {
    Shown(Box<Shown>),
    Hidden {
        r#ref: String,
        hidden: bool,
        reason: String,
    },
}

/// Replaces the extra information of an entity (#338): see [`meta::update`].
///
/// # Errors
///
/// `404` for an entity the catalog does not hold; as [`meta::update`].
pub async fn update_meta(
    editor_id: u64,
    kind: &str,
    namespace: &str,
    name: &str,
    input: &serde_json::Map<String, serde_json::Value>,
) -> laravel::Result<Updated> {
    let (entity, _) = find(kind, namespace, name).await?;
    let reference = entity.reference.to_string();
    let row = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(reference.as_str())).await?;
    let source = match &row {
        Some(row) => CatalogSource::first_where(CatalogSource::source.eq(row.source.as_str())).await?,
        None => None,
    };
    meta::update(editor_id, &reference, source.as_ref(), input).await?;
    let values = meta::values_of(&reference).await?;
    if !meta::admitted(Some(&values)) {
        let class = meta::class_for(&values, ulb_bundle_software_catalog::meta::Governs::Entry);
        return Ok(Updated::Hidden {
            reason: format!(
                "zone {} does not admit the entry's confidentiality class {class}: the entity is no longer shown here",
                crate::zones::ZONE
            ),
            r#ref: reference,
            hidden: true,
        });
    }
    Ok(Updated::Shown(Box::new(
        detail(editor_id, kind, namespace, name).await?,
    )))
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
