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

mod artifact;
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

pub use models::{
    CatalogChange, CatalogClassRequest, CatalogDocBlob, CatalogDocSite, CatalogEntity, CatalogEntityMeta, CatalogSource,
};

use crate::org::OrgUnit;
use crate::registry::BundleEntry;

/// The bundle's key.
pub const KEY: &str = rules::KEY;

/// The prefix of the entities' artifact IDs, `CE-<catalog_entities.id>`.
pub const PREFIX: &str = "CE";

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

/// A class change waiting for a second person: the checked values of the
/// extra information, intranet data like the entity; who asked is an
/// account id, named only to who sees them (CLS-01.7) [D].
impl Classified for CatalogClassRequest {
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
    /// Its confidentiality classes, one per group of the definition (CLS-01.6).
    pub classes: Vec<meta::ClassView>,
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

    /// The source without the conflicts on the services `hidden`.
    fn without(mut self, hidden: &BTreeSet<String>) -> Self {
        self.conflicts.retain(|reference| !hidden.contains(reference));
        self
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
    listing_without(viewer_id, filter, &BTreeSet::new()).await
}

/// [`listing`] as if the services `hidden` were not in the catalog (#835,
/// what the MCP door answers while it is not cleared for their class): no
/// entry, count, facet or source names one. An entity that stays but names
/// one (its system, its owner) is listed without that field, before the
/// filters and the facets are made, so neither a filter by it nor a facet
/// can tell it.
///
/// # Errors
///
/// A database error.
pub async fn listing_without(viewer_id: u64, filter: &Filter, hidden: &BTreeSet<String>) -> laravel::Result<Listing> {
    let all: Vec<Entity> = entities()
        .await?
        .into_iter()
        .filter(|entity| !hidden.contains(&entity.reference.to_string()))
        .collect();
    let summaries: Vec<Summary> = all
        .iter()
        .map(|entity| unnamed(view::summary(entity), hidden))
        .collect();
    let suspended = crate::outbox::connections::links::suspended_counts().await?;
    let values = meta::all_values().await?;
    let none = serde_json::Map::new();
    Ok(Listing {
        facets: view::facets_of(&summaries),
        total: all.len(),
        entities: view::list_of(summaries, filter)
            .into_iter()
            .map(|summary| Listed {
                suspended_connections: suspended.get(&summary.reference).copied().unwrap_or(0),
                classes: meta::classes_of(values.get(&summary.reference).unwrap_or(&none)),
                summary,
            })
            .collect(),
        sources: sources(viewer_id)
            .await?
            .into_iter()
            .map(|source| source.without(hidden))
            .filter(SourceView::has_news)
            .collect(),
    })
}

/// `summary` without the system and the owner it names when they are
/// `hidden`.
fn unnamed(mut summary: Summary, hidden: &BTreeSet<String>) -> Summary {
    for field in [&mut summary.part_of, &mut summary.owner] {
        if field.as_ref().is_some_and(|reference| hidden.contains(reference)) {
            *field = None;
        }
    }
    summary
}

/// One entity as its page shows it: the rules' detail, where it was read
/// and what that source says about it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Shown {
    #[serde(flatten)]
    pub detail: Detail,
    /// Its artifact ID `CE-<id>`, whose history `events.history` answers;
    /// `None` when the row is gone between the reads.
    pub artifact: Option<String>,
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
    let artifact = row.as_ref().map(|row| format!("{PREFIX}-{}", row.id));
    let source_row = match &row {
        Some(row) => CatalogSource::first_where(CatalogSource::source.eq(row.source.as_str())).await?,
        None => None,
    };
    let all_sources = sources(viewer_id).await?;
    let origin = row.and_then(|row| all_sources.iter().find(|source| source.source == row.source).cloned());
    Ok(Shown {
        artifact,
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
    shown_after_change(editor_id, &reference, kind, namespace, name).await
}

/// The entity after a change of its extra information: hidden when this
/// zone no longer admits its entry.
async fn shown_after_change(
    editor_id: u64,
    reference: &str,
    kind: &str,
    namespace: &str,
    name: &str,
) -> laravel::Result<Updated> {
    let reference = reference.to_owned();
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

/// Approves or withdraws the class change that waits for a second person
/// (CLS-01.7) of an entity, and shows the entity as
/// [`update_meta`] does.
///
/// # Errors
///
/// `404` for an entity the catalog does not hold; as [`meta::approve`] and
/// [`meta::withdraw`].
pub async fn decide_class_request(
    user_id: u64,
    kind: &str,
    namespace: &str,
    name: &str,
    approve: bool,
) -> laravel::Result<Updated> {
    let (entity, _) = find(kind, namespace, name).await?;
    let reference = entity.reference.to_string();
    let row = CatalogEntity::first_where(CatalogEntity::entity_ref.eq(reference.as_str())).await?;
    let source = match &row {
        Some(row) => CatalogSource::first_where(CatalogSource::source.eq(row.source.as_str())).await?,
        None => None,
    };
    if approve {
        meta::approve(user_id, &reference, source.as_ref()).await?;
    } else {
        meta::withdraw(user_id, &reference, source.as_ref()).await?;
    }
    shown_after_change(user_id, &reference, kind, namespace, name).await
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
            let row: Option<(i64, bool)> = db::query!(
                "INSERT INTO catalog_entities (entity_ref, kind, document, source, created_at, updated_at)
                 VALUES ({reference}, {kind}, CAST({json} AS jsonb), {source}, {now}, {now})
                 ON CONFLICT (entity_ref) DO UPDATE SET kind = EXCLUDED.kind, document = EXCLUDED.document,
                     updated_at = EXCLUDED.updated_at
                 WHERE catalog_entities.source = EXCLUDED.source
                 RETURNING id, (xmax = 0) AS inserted"
            )
            .select_one_as::<(i64, bool)>()
            .await?;
            if let Some((_, inserted)) = row {
                // Only a new entity of a GitLab source is linked: an update
                // keeps what a person did to the link, a removal included.
                if inserted && source.starts_with("gitlab:") {
                    crate::outbox::connections::links::link_new(crate::outbox::connections::GITLAB_KIND, &reference)
                        .await?;
                }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(part_of: Option<&str>, owner: Option<&str>) -> Summary {
        Summary {
            reference: "component:default/a".to_owned(),
            kind: "component".to_owned(),
            kind_label: "Component".to_owned(),
            namespace: "default".to_owned(),
            name: "a".to_owned(),
            title: "a".to_owned(),
            description: None,
            entity_type: None,
            lifecycle: None,
            owner: owner.map(str::to_owned),
            part_of: part_of.map(str::to_owned),
            tags: Vec::new(),
        }
    }

    /// A kept entity loses the system and the owner it names when they are
    /// hidden, each on its own, and nothing else.
    #[test]
    fn a_kept_entity_does_not_name_a_hidden_system_or_owner() {
        let hidden = BTreeSet::from(["system:default/geheim".to_owned()]);
        let shown = unnamed(
            summary(Some("system:default/geheim"), Some("group:default/team")),
            &hidden,
        );
        assert_eq!(
            (shown.part_of, shown.owner.as_deref()),
            (None, Some("group:default/team"))
        );
        let shown = unnamed(
            summary(Some("system:default/offen"), Some("system:default/geheim")),
            &hidden,
        );
        assert_eq!(
            (shown.part_of.as_deref(), shown.owner),
            (Some("system:default/offen"), None)
        );
        let shown = unnamed(summary(None, None), &hidden);
        assert_eq!((shown.part_of, shown.owner), (None, None));
    }

    /// A source keeps the conflicts on services that stay; one with only
    /// hidden conflicts has nothing to say any more.
    #[test]
    fn a_source_names_no_conflict_on_a_hidden_service() {
        let hidden = BTreeSet::from(["system:default/geheim".to_owned()]);
        let source = SourceView {
            source: "gitlab:1".to_owned(),
            path: "a/b".to_owned(),
            web_url: None,
            team: None,
            state: sync::READ.to_owned(),
            problem: None,
            refused: Vec::new(),
            conflicts: vec!["system:default/geheim".to_owned(), "system:default/offen".to_owned()],
        };
        let shown = source.clone().without(&hidden);
        assert_eq!(shown.conflicts, vec!["system:default/offen".to_owned()]);
        assert!(shown.has_news());
        let only = SourceView {
            conflicts: vec!["system:default/geheim".to_owned()],
            ..source
        };
        assert!(!only.without(&hidden).has_news());
    }
}
