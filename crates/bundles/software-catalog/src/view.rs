//! What the catalog pages, REST and MCP show (#336, CAT-05): a summary per
//! entity, the filtered list, the facets for the filters and the entity's
//! detail with its relations from both ends. Pure functions over the
//! entities, so the pages and the commands show the same.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::Value;

use crate::entity::{self, Entity, EntityRef, Kind, METADATA_ORDER, Relation, SPEC_ORDER};

/// Longest search text.
pub const MAX_QUERY: usize = 100;

/// One entity in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    #[serde(rename = "ref")]
    pub reference: String,
    pub kind: String,
    /// `Component`, `API`, ...; for unchecked kinds the kind as written.
    pub kind_label: String,
    pub namespace: String,
    pub name: String,
    /// `metadata.title`, else the name.
    pub title: String,
    pub description: Option<String>,
    #[serde(rename = "type")]
    pub entity_type: Option<String>,
    pub lifecycle: Option<String>,
    pub owner: Option<String>,
    /// The system (or for a system its domain, for a domain its parent).
    pub part_of: Option<String>,
    pub tags: Vec<String>,
}

/// A link of `metadata.links` that the pages may render.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Link {
    pub url: String,
    pub title: String,
}

/// One relation as the entity page lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RelationView {
    pub relation: Relation,
    pub target: String,
    /// The target's title when the catalog holds it; `None` marks a
    /// reference that points nowhere (yet).
    pub title: Option<String>,
}

/// An entity with everything its page shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub summary: Summary,
    pub links: Vec<Link>,
    /// Links whose URL is no web address: shown as text, never as a link.
    pub other_links: Vec<String>,
    pub annotations: Vec<(String, String)>,
    pub labels: Vec<(String, String)>,
    /// The file it was read from (`backstage.io/view-url`), a web URL.
    pub file_url: Option<String>,
    /// Where that file is edited (`backstage.io/edit-url`), a web URL.
    pub edit_url: Option<String>,
    pub relations: Vec<RelationView>,
    /// Fields the platform keeps but does not show, as paths.
    pub not_shown: Vec<String>,
    /// The document as the platform writes it.
    pub yaml: String,
}

/// The filters of the list; empty fields filter nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    pub kind: Option<String>,
    pub owner: Option<String>,
    pub part_of: Option<String>,
    pub lifecycle: Option<String>,
    pub entity_type: Option<String>,
    /// Words that must all appear in name, title, description or tags.
    pub text: Option<String>,
}

/// The values the filters offer, each sorted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Facets {
    pub kinds: Vec<String>,
    pub owners: Vec<String>,
    pub part_of: Vec<String>,
    pub lifecycles: Vec<String>,
    #[serde(rename = "types")]
    pub entity_types: Vec<String>,
}

fn target_of(entity: &Entity, wanted: Relation) -> Option<&EntityRef> {
    entity
        .relations
        .iter()
        .find(|(relation, _)| *relation == wanted)
        .map(|(_, target)| target)
}

fn texts(map: Option<&Value>) -> Vec<(String, String)> {
    map.and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(key, value)| value.as_str().map(|text| (key.clone(), text.to_owned())))
                .collect()
        })
        .unwrap_or_default()
}

/// The summary of `entity`.
#[must_use]
pub fn summary(entity: &Entity) -> Summary {
    let reference = &entity.reference;
    let tags = entity
        .document
        .pointer("/metadata/tags")
        .and_then(Value::as_array)
        .map(|tags| tags.iter().filter_map(Value::as_str).map(str::to_owned).collect())
        .unwrap_or_default();
    // A component's `subcomponentOf` is a `partOf` too; the system wins.
    let part_of = entity
        .relations
        .iter()
        .filter(|(relation, _)| *relation == Relation::PartOf)
        .min_by_key(|(_, target)| target.kind != "system")
        .map(|(_, target)| target.to_string());
    Summary {
        reference: reference.to_string(),
        kind: reference.kind.clone(),
        kind_label: entity
            .kind
            .map_or_else(|| raw_kind(entity), |kind| kind.label().to_owned()),
        namespace: reference.namespace.clone(),
        name: entity.text("metadata.name").unwrap_or(&reference.name).to_owned(),
        title: entity
            .text("metadata.title")
            .filter(|title| !title.trim().is_empty())
            .or_else(|| entity.text("metadata.name"))
            .unwrap_or(&reference.name)
            .to_owned(),
        description: entity.text("metadata.description").map(str::to_owned),
        entity_type: entity.text("spec.type").map(str::to_owned),
        lifecycle: entity.text("spec.lifecycle").map(str::to_owned),
        owner: target_of(entity, Relation::OwnedBy).map(ToString::to_string),
        part_of,
        tags,
    }
}

fn raw_kind(entity: &Entity) -> String {
    entity
        .document
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or(&entity.reference.kind)
        .to_owned()
}

fn same(wanted: Option<&String>, value: Option<&str>) -> bool {
    wanted.is_none_or(|wanted| value.is_some_and(|value| value.eq_ignore_ascii_case(wanted)))
}

fn matches(summary: &Summary, filter: &Filter) -> bool {
    let words = filter.text.as_deref().unwrap_or_default().to_lowercase();
    let haystack = [
        summary.name.as_str(),
        summary.title.as_str(),
        summary.description.as_deref().unwrap_or_default(),
        &summary.tags.join(" "),
    ]
    .join(" ")
    .to_lowercase();
    same(filter.kind.as_ref(), Some(&summary.kind))
        && same(filter.owner.as_ref(), summary.owner.as_deref())
        && same(filter.part_of.as_ref(), summary.part_of.as_deref())
        && same(filter.lifecycle.as_ref(), summary.lifecycle.as_deref())
        && same(filter.entity_type.as_ref(), summary.entity_type.as_deref())
        && words.split_whitespace().all(|word| haystack.contains(word))
}

/// Sort key: shown kinds from domain to resource, then other kinds, then
/// the title.
fn order(summary: &Summary) -> (usize, String, String) {
    let rank = Kind::parse(&summary.kind).map_or(Kind::ALL.len(), |kind| kind as usize);
    (rank, summary.title.to_lowercase(), summary.reference.clone())
}

/// The entities that pass `filter`, in list order.
#[must_use]
pub fn list(entities: &[Entity], filter: &Filter) -> Vec<Summary> {
    list_of(entities.iter().map(summary).collect(), filter)
}

/// The `summaries` that pass `filter`, in list order; for a caller that
/// changed the summaries first (the MCP door names no held service).
#[must_use]
pub fn list_of(mut summaries: Vec<Summary>, filter: &Filter) -> Vec<Summary> {
    summaries.retain(|summary| matches(summary, filter));
    summaries.sort_by_cached_key(order);
    summaries
}

/// The values the filters offer for `entities`.
#[must_use]
pub fn facets(entities: &[Entity]) -> Facets {
    facets_of(&entities.iter().map(summary).collect::<Vec<_>>())
}

/// The values the filters offer for `summaries`.
#[must_use]
pub fn facets_of(summaries: &[Summary]) -> Facets {
    let mut sets: [BTreeSet<String>; 5] = Default::default();
    for summary in summaries.iter().cloned() {
        sets[0].insert(summary.kind);
        sets[1].extend(summary.owner);
        sets[2].extend(summary.part_of);
        sets[3].extend(summary.lifecycle);
        sets[4].extend(summary.entity_type);
    }
    let [kinds, owners, part_of, lifecycles, entity_types] = sets.map(|set| set.into_iter().collect());
    Facets {
        kinds,
        owners,
        part_of,
        lifecycles,
        entity_types,
    }
}

/// The page of `entity`, its relations taken from every entity of `all`.
#[must_use]
pub fn detail(entity: &Entity, all: &[Entity]) -> Detail {
    let titles: BTreeMap<&EntityRef, String> = all
        .iter()
        .map(|other| (&other.reference, summary(other).title))
        .collect();
    let relations = entity::all_relations(all)
        .remove(&entity.reference)
        .unwrap_or_default()
        .into_iter()
        .map(|(relation, target)| RelationView {
            relation,
            title: titles.get(&target).cloned(),
            target: target.to_string(),
        })
        .collect();
    let (links, other_links) = links_of(entity);
    Detail {
        summary: summary(entity),
        links,
        other_links,
        annotations: texts(entity.document.pointer("/metadata/annotations")),
        labels: texts(entity.document.pointer("/metadata/labels")),
        file_url: web_annotation(entity, "backstage.io/view-url"),
        edit_url: web_annotation(entity, "backstage.io/edit-url"),
        relations,
        not_shown: not_shown(&entity.document),
        yaml: crate::write_file(std::slice::from_ref(&entity.document)),
    }
}

/// The annotation `key` when it is a web URL.
fn web_annotation(entity: &Entity, key: &str) -> Option<String> {
    let annotations = entity.document.get("metadata")?.get("annotations")?;
    annotations
        .get(key)?
        .as_str()
        .filter(|url| entity::is_web_url(url))
        .map(str::to_owned)
}

fn links_of(entity: &Entity) -> (Vec<Link>, Vec<String>) {
    let mut links = Vec::new();
    let mut other = Vec::new();
    let given = entity.document.pointer("/metadata/links").and_then(Value::as_array);
    for link in given.into_iter().flatten() {
        let url = link.get("url").and_then(Value::as_str).unwrap_or_default();
        if entity::is_web_url(url) {
            let title = link.get("title").and_then(Value::as_str).unwrap_or(url);
            links.push(Link {
                url: url.to_owned(),
                title: title.to_owned(),
            });
        } else {
            other.push(url.to_owned());
        }
    }
    (links, other)
}

/// Paths of the fields the pages do not show.
fn not_shown(document: &Value) -> Vec<String> {
    let mut paths = Vec::new();
    let Some(root) = document.as_object() else { return paths };
    for (key, value) in root {
        let known: &[&str] = match key.as_str() {
            "apiVersion" | "kind" => continue,
            "metadata" => &METADATA_ORDER,
            "spec" => &SPEC_ORDER,
            _ => {
                paths.push(key.clone());
                continue;
            }
        };
        if let Some(map) = value.as_object() {
            paths.extend(
                map.keys()
                    .filter(|inner| !known.contains(&inner.as_str()))
                    .map(|inner| format!("{key}.{inner}")),
            );
        }
    }
    paths
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
