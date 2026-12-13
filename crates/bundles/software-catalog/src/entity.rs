//! Entities of Backstage's descriptor format (#336, CAT-02): references,
//! validation per kind, relations and the canonical key order.
//!
//! Source: Backstage, `docs/features/software-catalog/descriptor-format.md`
//! and `references.md` (read 2026-12-11). The rules here are Backstage's
//! defaults, so a file the platform accepts is one Backstage accepts.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::Serialize;
use serde_json::{Map, Value};

/// The `apiVersion` values of the kinds shown here.
pub const API_VERSIONS: [&str; 2] = ["backstage.io/v1alpha1", "backstage.io/v1beta1"];

/// The namespace of an entity that names none.
pub const DEFAULT_NAMESPACE: &str = "default";

/// Longest name, namespace or tag.
pub const MAX_NAME: usize = 63;

/// The kinds the catalog shows and checks. Other kinds (Group, User,
/// Template, Location, own kinds) are kept as they are, unchecked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Domain,
    System,
    Component,
    Api,
    Resource,
}

impl Kind {
    /// Every shown kind, from the widest to the narrowest.
    pub const ALL: [Self; 5] = [Self::Domain, Self::System, Self::Component, Self::Api, Self::Resource];

    /// The kind as a reference writes it (lower case).
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Domain => "domain",
            Self::System => "system",
            Self::Component => "component",
            Self::Api => "api",
            Self::Resource => "resource",
        }
    }

    /// The kind as a descriptor file writes it.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Domain => "Domain",
            Self::System => "System",
            Self::Component => "Component",
            Self::Api => "API",
            Self::Resource => "Resource",
        }
    }

    /// The shown kind named `text`, case ignored.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key().eq_ignore_ascii_case(text))
    }
}

/// A complete entity reference `kind:namespace/name`, lower case, as
/// Backstage compares them (case-insensitive).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EntityRef {
    pub kind: String,
    pub namespace: String,
    pub name: String,
}

impl fmt::Display for EntityRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}/{}", self.kind, self.namespace, self.name)
    }
}

impl Serialize for EntityRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> serde::Deserialize<'de> for EntityRef {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse_full(&text).ok_or_else(|| serde::de::Error::custom(format!("no reference: {text}")))
    }
}

impl EntityRef {
    /// Reads `[kind:][namespace/]name` as Backstage's `parseEntityRef`
    /// does: a missing kind is `default_kind` (none: the kind is
    /// required), a missing namespace `namespace`; every part must be
    /// there, but its characters are not checked (Backstage's own example
    /// owner `petstore@example.com` is accepted), only control characters
    /// are refused.
    ///
    /// # Errors
    ///
    /// A message for the problem list.
    pub fn parse(text: &str, default_kind: Option<&str>, namespace: &str) -> Result<Self, String> {
        let (kind, rest) = match text.split_once(':') {
            Some((kind, rest)) => (kind, rest),
            None => match default_kind {
                Some(kind) => (kind, text),
                None => return Err(format!("`{text}` needs a kind, e.g. `component:{text}`")),
            },
        };
        let (space, name) = rest.split_once('/').unwrap_or((namespace, rest));
        if [kind, space, name].iter().any(|part| part.trim().is_empty()) || text.chars().any(char::is_control) {
            return Err(format!("`{text}` is not a reference `[kind:][namespace/]name`"));
        }
        Ok(Self {
            kind: kind.to_lowercase(),
            namespace: space.to_lowercase(),
            name: name.to_lowercase(),
        })
    }

    /// The reference of a complete `kind:namespace/name` text.
    #[must_use]
    pub fn parse_full(text: &str) -> Option<Self> {
        Self::parse(text, None, "").ok()
    }

    /// The shown kind of the reference, if it is one.
    #[must_use]
    pub fn shown_kind(&self) -> Option<Kind> {
        Kind::parse(&self.kind)
    }
}

/// Backstage's default name rule: 1 to 63 characters, runs of
/// `[a-zA-Z0-9]` separated by one of `-_.`.
///
/// # Errors
///
/// What is wrong.
pub fn check_name(name: &str) -> Result<(), String> {
    separated(name, |c| c.is_ascii_alphanumeric(), &['-', '_', '.'])
        .then_some(())
        .ok_or_else(|| {
            "a name has 1 to 63 characters: letters and digits, single `-`, `_` or `.` between them".to_owned()
        })
}

/// Backstage's namespace rule: runs of `[a-zA-Z0-9]` separated by `-`.
///
/// # Errors
///
/// What is wrong.
pub fn check_namespace(namespace: &str) -> Result<(), String> {
    separated(namespace, |c| c.is_ascii_alphanumeric(), &['-'])
        .then_some(())
        .ok_or_else(|| "a namespace has 1 to 63 characters: letters and digits, single `-` between them".to_owned())
}

/// Backstage's tag rule: runs of `[a-z0-9:+#]` separated by `-`.
///
/// # Errors
///
/// What is wrong.
pub fn check_tag(tag: &str) -> Result<(), String> {
    separated(
        tag,
        |c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, ':' | '+' | '#'),
        &['-'],
    )
    .then_some(())
    .ok_or_else(|| format!("tag `{tag}`: 1 to 63 characters of `a-z 0-9 : + #`, single `-` between them"))
}

fn separated(text: &str, run: impl Fn(char) -> bool, separators: &[char]) -> bool {
    let mut last_was_separator = true;
    for c in text.chars() {
        if run(c) {
            last_was_separator = false;
        } else if separators.contains(&c) && !last_was_separator {
            last_was_separator = true;
        } else {
            return false;
        }
    }
    !text.is_empty() && text.len() <= MAX_NAME && !last_was_separator
}

/// One thing wrong with a document: the field and what is wrong.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Problem {
    pub field: String,
    pub message: String,
}

impl Problem {
    pub(crate) fn new(field: &str, message: impl Into<String>) -> Self {
        Self {
            field: field.to_owned(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.message)
    }
}

/// The relation types Backstage derives from the fields here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Relation {
    OwnedBy,
    OwnerOf,
    PartOf,
    HasPart,
    DependsOn,
    DependencyOf,
    ProvidesApi,
    ApiProvidedBy,
    ConsumesApi,
    ApiConsumedBy,
}

impl Relation {
    /// The relation seen from the other end.
    #[must_use]
    pub const fn reverse(self) -> Self {
        match self {
            Self::OwnedBy => Self::OwnerOf,
            Self::OwnerOf => Self::OwnedBy,
            Self::PartOf => Self::HasPart,
            Self::HasPart => Self::PartOf,
            Self::DependsOn => Self::DependencyOf,
            Self::DependencyOf => Self::DependsOn,
            Self::ProvidesApi => Self::ApiProvidedBy,
            Self::ApiProvidedBy => Self::ProvidesApi,
            Self::ConsumesApi => Self::ApiConsumedBy,
            Self::ApiConsumedBy => Self::ConsumesApi,
        }
    }
}

/// How a reference field of `spec` is read.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RefField {
    pub(crate) name: &'static str,
    pub(crate) list: bool,
    pub(crate) default_kind: Option<&'static str>,
    /// Kinds a target may have; empty: any.
    pub(crate) kinds: &'static [&'static str],
    relation: Relation,
}

const fn one(
    name: &'static str,
    default_kind: Option<&'static str>,
    kinds: &'static [&'static str],
    relation: Relation,
) -> RefField {
    RefField {
        name,
        list: false,
        default_kind,
        kinds,
        relation,
    }
}

const fn many(
    name: &'static str,
    default_kind: Option<&'static str>,
    kinds: &'static [&'static str],
    relation: Relation,
) -> RefField {
    RefField {
        name,
        list: true,
        default_kind,
        kinds,
        relation,
    }
}

const OWNER: RefField = RefField {
    name: "owner",
    list: false,
    default_kind: Some("group"),
    kinds: &["group", "user"],
    relation: Relation::OwnedBy,
};
const DEPENDS: [&str; 2] = ["component", "resource"];

/// The required text fields and the reference fields of `kind`'s spec.
pub(crate) fn spec_rules(kind: Kind) -> (&'static [&'static str], Vec<RefField>) {
    match kind {
        Kind::Component => (
            &["type", "lifecycle"],
            vec![
                OWNER,
                one("system", Some("system"), &["system"], Relation::PartOf),
                one("subcomponentOf", Some("component"), &["component"], Relation::PartOf),
                many("providesApis", Some("api"), &["api"], Relation::ProvidesApi),
                many("consumesApis", Some("api"), &["api"], Relation::ConsumesApi),
                many("dependsOn", None, &DEPENDS, Relation::DependsOn),
                many("dependencyOf", None, &DEPENDS, Relation::DependencyOf),
            ],
        ),
        Kind::Api => (
            &["type", "lifecycle", "definition"],
            vec![OWNER, one("system", Some("system"), &["system"], Relation::PartOf)],
        ),
        Kind::Resource => (
            &["type"],
            vec![
                OWNER,
                one("system", Some("system"), &["system"], Relation::PartOf),
                many("dependsOn", None, &DEPENDS, Relation::DependsOn),
                many("dependencyOf", None, &DEPENDS, Relation::DependencyOf),
            ],
        ),
        Kind::System => (
            &[],
            vec![OWNER, one("domain", Some("domain"), &["domain"], Relation::PartOf)],
        ),
        Kind::Domain => (
            &[],
            vec![OWNER, one("subdomainOf", Some("domain"), &["domain"], Relation::PartOf)],
        ),
    }
}

/// The spec keys in the order the platform writes them.
pub const SPEC_ORDER: [&str; 12] = [
    "type",
    "lifecycle",
    "owner",
    "system",
    "domain",
    "subdomainOf",
    "subcomponentOf",
    "providesApis",
    "consumesApis",
    "dependsOn",
    "dependencyOf",
    "definition",
];

/// The metadata keys in the order the platform writes them.
pub const METADATA_ORDER: [&str; 8] = [
    "name",
    "namespace",
    "title",
    "description",
    "labels",
    "annotations",
    "tags",
    "links",
];

/// One accepted document.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entity {
    #[serde(rename = "ref")]
    pub reference: EntityRef,
    /// `None` for kinds the catalog keeps but does not check.
    pub kind: Option<Kind>,
    /// Its own outgoing relations, from its spec.
    pub relations: Vec<(Relation, EntityRef)>,
    /// The document as written (unknown fields included).
    pub document: Value,
}

impl Entity {
    /// The text at `metadata.<field>` or `spec.<field>` (`path` is
    /// `metadata.title` and the like).
    #[must_use]
    pub fn text(&self, path: &str) -> Option<&str> {
        let (part, field) = path.split_once('.')?;
        self.document.get(part)?.get(field)?.as_str()
    }
}

/// Reads one document.
///
/// # Errors
///
/// Every problem found, each with its field.
pub fn read(document: &Value) -> Result<Entity, Vec<Problem>> {
    let mut problems = Vec::new();
    let Some(root) = document.as_object() else {
        return Err(vec![Problem::new(
            "",
            "a document is a map with apiVersion, kind, metadata and spec",
        )]);
    };
    let kind_text = root.get("kind").and_then(Value::as_str).unwrap_or_default();
    if kind_text.is_empty() || kind_text.len() > MAX_NAME || !kind_text.chars().all(|c| c.is_ascii_alphanumeric()) {
        problems.push(Problem::new("kind", "is required: 1 to 63 letters or digits"));
    }
    let kind = Kind::parse(kind_text);
    let api_version = root.get("apiVersion").and_then(Value::as_str).unwrap_or_default();
    match kind {
        Some(_) if !API_VERSIONS.contains(&api_version) => {
            problems.push(Problem::new(
                "apiVersion",
                format!("must be one of {}", API_VERSIONS.join(", ")),
            ));
        }
        None if api_version.is_empty() => problems.push(Problem::new("apiVersion", "is required")),
        _ => {}
    }
    let metadata = root.get("metadata").and_then(Value::as_object);
    let (name, namespace) = read_metadata(metadata, &mut problems);
    let mut relations = Vec::new();
    if let Some(kind) = kind {
        read_spec(kind, root.get("spec"), &namespace, &mut relations, &mut problems);
    }
    if !problems.is_empty() {
        problems.sort();
        return Err(problems);
    }
    let reference = EntityRef {
        kind: kind.map_or_else(|| kind_text.to_ascii_lowercase(), |kind| kind.key().to_owned()),
        namespace,
        name: name.to_ascii_lowercase(),
    };
    Ok(Entity {
        reference,
        kind,
        relations,
        document: document.clone(),
    })
}

/// Name and namespace (lower case) of `metadata`, problems collected.
fn read_metadata(metadata: Option<&Map<String, Value>>, problems: &mut Vec<Problem>) -> (String, String) {
    let Some(metadata) = metadata else {
        problems.push(Problem::new("metadata", "is required"));
        return (String::new(), DEFAULT_NAMESPACE.to_owned());
    };
    let name = metadata.get("name").and_then(Value::as_str).unwrap_or_default();
    if let Err(message) = check_name(name) {
        problems.push(Problem::new("metadata.name", message));
    }
    let namespace = match metadata.get("namespace") {
        None | Some(Value::Null) => DEFAULT_NAMESPACE.to_owned(),
        Some(Value::String(namespace)) => {
            if let Err(message) = check_namespace(namespace) {
                problems.push(Problem::new("metadata.namespace", message));
            }
            namespace.to_ascii_lowercase()
        }
        Some(_) => {
            problems.push(Problem::new("metadata.namespace", "must be text"));
            DEFAULT_NAMESPACE.to_owned()
        }
    };
    for field in ["title", "description"] {
        if metadata.get(field).is_some_and(|value| !value.is_string()) {
            problems.push(Problem::new(&format!("metadata.{field}"), "must be text"));
        }
    }
    for field in ["labels", "annotations"] {
        match metadata.get(field) {
            None => {}
            Some(Value::Object(map)) if map.values().all(Value::is_string) => {}
            Some(_) => problems.push(Problem::new(&format!("metadata.{field}"), "must map keys to text")),
        }
    }
    read_tags(metadata.get("tags"), problems);
    read_links(metadata.get("links"), problems);
    (name.to_owned(), namespace)
}

fn read_tags(tags: Option<&Value>, problems: &mut Vec<Problem>) {
    match tags {
        None => {}
        Some(Value::Array(tags)) => {
            for (index, tag) in tags.iter().enumerate() {
                let checked = tag
                    .as_str()
                    .ok_or_else(|| "must be text".to_owned())
                    .and_then(check_tag);
                if let Err(message) = checked {
                    problems.push(Problem::new(&format!("metadata.tags[{index}]"), message));
                }
            }
        }
        Some(_) => problems.push(Problem::new("metadata.tags", "must be a list")),
    }
}

fn read_links(links: Option<&Value>, problems: &mut Vec<Problem>) {
    match links {
        None => {}
        Some(Value::Array(links)) => {
            for (index, link) in links.iter().enumerate() {
                // Backstage takes any URI; the pages render only web URLs as
                // links (`view::Detail::other_links`).
                let url = link.get("url").and_then(Value::as_str).unwrap_or_default();
                if url.trim().is_empty() {
                    problems.push(Problem::new(
                        &format!("metadata.links[{index}].url"),
                        "is required text",
                    ));
                }
                for field in ["title", "icon", "type"] {
                    if link.get(field).is_some_and(|value| !value.is_string()) {
                        problems.push(Problem::new(
                            &format!("metadata.links[{index}].{field}"),
                            "must be text",
                        ));
                    }
                }
            }
        }
        Some(_) => problems.push(Problem::new("metadata.links", "must be a list")),
    }
}

/// Whether `url` is an absolute `http`/`https` URL: the only links the
/// pages render (no `javascript:` or `data:`).
#[must_use]
pub fn is_web_url(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    let rest = lower.strip_prefix("https://").or_else(|| lower.strip_prefix("http://"));
    rest.is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/') && !url.chars().any(char::is_whitespace))
}

fn read_spec(
    kind: Kind,
    spec: Option<&Value>,
    namespace: &str,
    relations: &mut Vec<(Relation, EntityRef)>,
    problems: &mut Vec<Problem>,
) {
    let Some(spec) = spec.and_then(Value::as_object) else {
        problems.push(Problem::new("spec", "is required"));
        return;
    };
    let (required, fields) = spec_rules(kind);
    for field in required {
        let given = spec.get(*field);
        let substituted = *field == "definition" && given.is_some_and(is_substitution);
        if !substituted && given.and_then(Value::as_str).is_none_or(str::is_empty) {
            problems.push(Problem::new(&format!("spec.{field}"), "is required text"));
        }
    }
    for field in ["type", "lifecycle", "definition"] {
        if spec.get(field).is_some_and(|value| !value.is_string()) && !required.contains(&field) {
            problems.push(Problem::new(&format!("spec.{field}"), "must be text"));
        }
    }
    for field in fields {
        read_ref_field(&field, spec.get(field.name), namespace, relations, problems);
    }
}

/// A Backstage substitution (`$text`, `$json`, `$yaml` with a location):
/// Backstage reads the target while it ingests; the platform keeps the map
/// and shows the location.
#[must_use]
pub fn is_substitution(value: &Value) -> bool {
    value.as_object().is_some_and(|map| {
        map.len() == 1
            && ["$text", "$json", "$yaml"]
                .iter()
                .any(|key| map.get(*key).is_some_and(Value::is_string))
    })
}

fn read_ref_field(
    field: &RefField,
    value: Option<&Value>,
    namespace: &str,
    relations: &mut Vec<(Relation, EntityRef)>,
    problems: &mut Vec<Problem>,
) {
    let path = format!("spec.{}", field.name);
    let texts: Vec<(String, Option<&str>)> = match (value, field.list) {
        (None, _) => {
            if field.name == "owner" {
                problems.push(Problem::new(&path, "is required"));
            }
            return;
        }
        (Some(Value::String(text)), false) => vec![(path.clone(), Some(text.as_str()))],
        (Some(Value::Array(items)), true) => items
            .iter()
            .enumerate()
            .map(|(index, item)| (format!("{path}[{index}]"), item.as_str()))
            .collect(),
        (Some(_), list) => {
            problems.push(Problem::new(
                &path,
                if list {
                    "must be a list of references"
                } else {
                    "must be a reference"
                },
            ));
            return;
        }
    };
    for (at, text) in texts {
        let Some(text) = text else {
            problems.push(Problem::new(&at, "must be a reference"));
            continue;
        };
        match EntityRef::parse(text, field.default_kind, namespace) {
            Err(message) => problems.push(Problem::new(&at, message)),
            Ok(target) if !field.kinds.is_empty() && !field.kinds.contains(&target.kind.as_str()) => {
                problems.push(Problem::new(
                    &at,
                    format!("must point to a {}", field.kinds.join(" or ")),
                ));
            }
            Ok(target) => relations.push((field.relation, target)),
        }
    }
}

/// Every relation of every entity, both directions, de-duplicated: what an
/// entity page lists (Backstage's derived `relations`).
#[must_use]
pub fn all_relations(entities: &[Entity]) -> BTreeMap<EntityRef, BTreeSet<(Relation, EntityRef)>> {
    let mut all: BTreeMap<EntityRef, BTreeSet<(Relation, EntityRef)>> = BTreeMap::new();
    for entity in entities {
        all.entry(entity.reference.clone()).or_default();
        for (relation, target) in &entity.relations {
            all.entry(entity.reference.clone())
                .or_default()
                .insert((*relation, target.clone()));
            all.entry(target.clone())
                .or_default()
                .insert((relation.reverse(), entity.reference.clone()));
        }
    }
    all
}

/// References of shown kinds that point to no entity of `entities`:
/// `(source, target)`. Owners (groups and users) are not checked: teams
/// come from the organisation (#338).
#[must_use]
pub fn dangling(entities: &[Entity]) -> Vec<(EntityRef, EntityRef)> {
    let known: BTreeSet<&EntityRef> = entities.iter().map(|entity| &entity.reference).collect();
    let mut found: Vec<(EntityRef, EntityRef)> = entities
        .iter()
        .flat_map(|entity| {
            entity
                .relations
                .iter()
                .map(move |(_, target)| (&entity.reference, target))
        })
        .filter(|(_, target)| target.shown_kind().is_some() && !known.contains(target))
        .map(|(source, target)| (source.clone(), target.clone()))
        .collect();
    found.sort();
    found.dedup();
    found
}

/// References that more than one entity of `entities` claims.
#[must_use]
pub fn duplicates(entities: &[Entity]) -> Vec<EntityRef> {
    let mut seen = BTreeSet::new();
    let mut twice = BTreeSet::new();
    for entity in entities {
        if !seen.insert(&entity.reference) {
            twice.insert(entity.reference.clone());
        }
    }
    twice.into_iter().collect()
}

/// `document` with its keys in the platform's order: envelope, then the
/// known metadata and spec keys, then every other key as it came. Values
/// are not changed, so `canonical` never loses data.
#[must_use]
pub fn canonical(document: &Value) -> Value {
    let Some(root) = document.as_object() else {
        return document.clone();
    };
    let mut out = ordered(root, &["apiVersion", "kind", "metadata", "spec"]);
    if let Some(Value::Object(metadata)) = out.get("metadata") {
        let metadata = ordered(metadata, &METADATA_ORDER);
        out.insert("metadata".to_owned(), Value::Object(metadata));
    }
    if let Some(Value::Object(spec)) = out.get("spec") {
        let spec = ordered(spec, &SPEC_ORDER);
        out.insert("spec".to_owned(), Value::Object(spec));
    }
    Value::Object(out)
}

fn ordered(map: &Map<String, Value>, first: &[&str]) -> Map<String, Value> {
    let mut out = Map::new();
    for key in first {
        if let Some(value) = map.get(*key) {
            out.insert((*key).to_owned(), value.clone());
        }
    }
    for (key, value) in map {
        if !first.contains(&key.as_str()) {
            out.insert(key.clone(), value.clone());
        }
    }
    out
}

#[cfg(test)]
#[path = "entity_tests.rs"]
mod tests;
