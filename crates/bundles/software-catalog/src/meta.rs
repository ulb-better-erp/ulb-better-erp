//! What the department records about an entity beside its
//! `catalog-info.yaml` (#338, CAT-04): fields defined as data in the shape
//! of a `DocType` (`okf/architecture/doctypes.md`), so a new field appears in
//! the form, the API and MCP without code. The bundled definition is
//! `fixtures/catalog-entity-meta.json`; the doctype engine (bundle 23)
//! takes the same file over once it exists.
//!
//! Field types: `text`, `select`, `org_unit` (an organisation unit's id)
//! and `stakeholders` (persons and units, each with a role), and
//! `confidentiality`: a confidentiality class (Vertraulichkeitsklasse) on
//! the platform's scale, V1 to V3; V4 is never processed. Which and how many
//! classes an entity has is data too (bundled: data, software code,
//! documentation, KPIs); a class field may say what it governs: exactly one
//! governs the catalog entry, at most one the docs pages, at most one the
//! service's data (connections and BI, #368, okf/architecture/data-access.md),
//! at most one its KPIs (metrics and BI aggregates, CLS-01, #706). A class
//! field may take its value from another one when none is given
//! (`default_from`: the KPI class is the data class unless set).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ulb_core::InformationClass;

/// The bundled definition.
pub const DEFINITION: &str = include_str!("../fixtures/catalog-entity-meta.json");

/// The field holding the owning team.
pub const OWNER_FIELD: &str = "owning_unit";

/// Longest text of a `text` field without its own `max_length`, and of a role.
pub const MAX_TEXT: usize = 500;

/// Most stakeholders of one entity.
pub const MAX_STAKEHOLDERS: usize = 50;

/// A field's type and what it allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldType {
    Text {
        #[serde(default)]
        max_length: Option<usize>,
    },
    Select {
        options: Vec<String>,
    },
    OrgUnit,
    Stakeholders,
    /// A confidentiality class: `options` are classes V1 to V3.
    Confidentiality {
        options: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        governs: Option<Governs>,
    },
}

/// What the zone rule of a confidentiality class applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Governs {
    /// The catalog entry: list, search, page and relations.
    Entry,
    /// The docs pages (#340).
    Docs,
    /// The service's data: what may go to a connection and who sees it in
    /// BI (#368, DAC-01, DAC-02). Without such a field every service counts
    /// as V2.
    Data,
    /// The service's KPIs: its metrics and the aggregates of its BI
    /// datasets (CLS-01). The bundled field takes the data class when none
    /// is given.
    Kpi,
}

/// One field of the definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub key: String,
    pub label: String,
    #[serde(flatten)]
    pub kind: FieldType,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub default: Option<Value>,
    /// Another field of the same type whose value this one takes when none
    /// is given (CLS-01.2), instead of a fixed `default`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_from: Option<String>,
}

/// The definition: its fields in the order the form shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Definition {
    pub name: String,
    pub label: String,
    #[serde(default)]
    pub description: String,
    pub fields: Vec<Field>,
}

impl Definition {
    /// The keys of the confidentiality fields governing `what`.
    #[must_use]
    pub fn fields_governing(&self, what: Governs) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|field| matches!(field.kind, FieldType::Confidentiality { governs: Some(governs), .. } if governs == what))
            .map(|field| field.key.as_str())
            .collect()
    }

    /// The key of the class governing `what`: the docs follow the entry's
    /// class when no field governs them.
    #[must_use]
    pub fn governing(&self, what: Governs) -> Option<&str> {
        self.fields_governing(what).first().copied().or_else(|| {
            if what == Governs::Docs {
                self.governing(Governs::Entry)
            } else {
                None
            }
        })
    }
}

/// A stakeholder: a person (an account id) or an organisation unit, with
/// the role it plays.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Party {
    Person(u64),
    Unit(u64),
}

/// One stakeholder entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stakeholder {
    #[serde(flatten)]
    pub party: Party,
    pub role: String,
}

/// A value the definition refuses: the field and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Refusal {
    pub field: String,
    pub message: String,
}

impl Refusal {
    fn new(field: &str, message: impl Into<String>) -> Self {
        Self {
            field: field.to_owned(),
            message: message.into(),
        }
    }
}

fn is_key(key: &str) -> bool {
    let mut chars = key.chars();
    chars.next().is_some_and(|first| first.is_ascii_lowercase())
        && key.len() <= 63
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// Reads and checks a definition.
///
/// # Errors
///
/// No JSON of the shape; a key twice or not `snake_case`; a select
/// without options or a default it does not offer; no required
/// confidentiality field required with classes V1 to V3 only, not exactly
/// one governing the entry, more than one governing the docs, the data or
/// the KPIs; a `default_from` beside a `default`, naming no other field of
/// the same type, or naming one that takes its own value from elsewhere.
pub fn parse(text: &str) -> Result<Definition, String> {
    let definition: Definition = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let mut keys = BTreeSet::new();
    for field in &definition.fields {
        if !is_key(&field.key) {
            return Err(format!("field key {:?} is not snake_case", field.key));
        }
        if !keys.insert(field.key.as_str()) {
            return Err(format!("field {} is defined twice", field.key));
        }
        if let FieldType::Select { options } | FieldType::Confidentiality { options, .. } = &field.kind {
            if options.is_empty() {
                return Err(format!("field {} offers no option", field.key));
            }
            if let Some(default) = &field.default
                && !default
                    .as_str()
                    .is_some_and(|value| options.iter().any(|option| option == value))
            {
                return Err(format!("field {}: the default is no option", field.key));
            }
        }
    }
    for field in &definition.fields {
        if let FieldType::Confidentiality { options, .. } = &field.kind {
            check_class_field(&field.key, field.required, options)?;
        }
    }
    match definition.fields_governing(Governs::Entry).len() {
        1 => {}
        0 => return Err("a confidentiality field governing the entry is required".to_owned()),
        _ => return Err("only one confidentiality field governs the entry".to_owned()),
    }
    if definition.fields_governing(Governs::Docs).len() > 1 {
        return Err("only one confidentiality field governs the docs".to_owned());
    }
    if definition.fields_governing(Governs::Data).len() > 1 {
        return Err("only one confidentiality field governs the data".to_owned());
    }
    if definition.fields_governing(Governs::Kpi).len() > 1 {
        return Err("only one confidentiality field governs the KPIs".to_owned());
    }
    for field in &definition.fields {
        check_default_from(&definition, field)?;
    }
    Ok(definition)
}

fn check_default_from(definition: &Definition, field: &Field) -> Result<(), String> {
    let Some(from) = &field.default_from else { return Ok(()) };
    if field.default.is_some() {
        return Err(format!("field {} has a default and a default_from", field.key));
    }
    let source = definition
        .fields
        .iter()
        .find(|other| &other.key == from && other.key != field.key)
        .ok_or_else(|| format!("field {}: default_from names no other field", field.key))?;
    if std::mem::discriminant(&source.kind) != std::mem::discriminant(&field.kind) {
        return Err(format!(
            "field {}: default_from names a field of another type",
            field.key
        ));
    }
    if source.default_from.is_some() {
        return Err(format!(
            "field {}: default_from names a field that takes its own value from elsewhere",
            field.key
        ));
    }
    Ok(())
}

fn check_class_field(key: &str, required: bool, options: &[String]) -> Result<(), String> {
    if !required {
        return Err(format!("{key} is required"));
    }
    for option in options {
        match option.parse::<InformationClass>() {
            Ok(InformationClass::V4) => return Err(format!("{key}: V4 is never processed, no option V4")),
            Ok(_) => {}
            Err(_) => return Err(format!("{key}: {option:?} is no confidentiality class")),
        }
    }
    Ok(())
}

/// The bundled definition.
///
/// # Errors
///
/// When the bundled file breaks its own rules (a test reads it).
pub fn bundled() -> Result<Definition, String> {
    parse(DEFINITION)
}

/// Checks `input` (a map of field values) against `definition`: unknown
/// fields and values of the wrong type are refused, an empty value
/// removes an optional field, defaults fill what is missing.
///
/// # Errors
///
/// Every refused value, each with its field.
pub fn check(definition: &Definition, input: &Map<String, Value>) -> Result<Map<String, Value>, Vec<Refusal>> {
    let mut refusals: Vec<Refusal> = input
        .keys()
        .filter(|key| !definition.fields.iter().any(|field| &field.key == *key))
        .map(|key| Refusal::new(key, "is no field of the definition"))
        .collect();
    let mut values = Map::new();
    for field in &definition.fields {
        let given = input.get(&field.key).filter(|value| !is_empty(value));
        if given.is_none() && field.default_from.is_some() {
            continue;
        }
        match given.or(field.default.as_ref()) {
            None if field.required => refusals.push(Refusal::new(&field.key, "is required")),
            None => {}
            Some(value) => match check_value(field, value) {
                Ok(value) => {
                    values.insert(field.key.clone(), value);
                }
                Err(message) => refusals.push(Refusal::new(&field.key, message)),
            },
        }
    }
    fill_derived(definition, &mut values);
    for field in &definition.fields {
        let from = field.default_from.as_deref();
        if field.required
            && from.is_some_and(|from| !refusals.iter().any(|refusal| refusal.field == from))
            && !values.contains_key(&field.key)
        {
            refusals.push(Refusal::new(&field.key, "is required"));
        }
    }
    if refusals.is_empty() { Ok(values) } else { Err(refusals) }
}

/// Fills every field of `definition` that takes its value from another
/// (`default_from`) and has none in `values`, from that other field's value
/// (CLS-01.2: a service stored before the KPI class reads its data class).
pub fn fill_derived(definition: &Definition, values: &mut Map<String, Value>) {
    for field in &definition.fields {
        if let Some(from) = &field.default_from
            && !values.contains_key(&field.key)
            && let Some(value) = values.get(from).cloned()
        {
            values.insert(field.key.clone(), value);
        }
    }
}

/// The class in field `key` of `values`; without a value the field's
/// `default_from` (its value or default), else its own `default`; V2 when
/// none of them gives one.
#[must_use]
pub fn class_in(definition: &Definition, values: &Map<String, Value>, key: &str) -> InformationClass {
    if values.contains_key(key) {
        return class_of(values, key);
    }
    let Some(field) = definition.fields.iter().find(|field| field.key == key) else {
        return InformationClass::default();
    };
    match &field.default_from {
        Some(from) if values.contains_key(from) => class_of(values, from),
        Some(from) => default_class(definition.fields.iter().find(|other| &other.key == from)),
        None => default_class(Some(field)),
    }
}

fn default_class(field: Option<&Field>) -> InformationClass {
    field
        .and_then(|field| field.default.as_ref())
        .and_then(Value::as_str)
        .and_then(|text| text.parse().ok())
        .unwrap_or_default()
}

/// A class group whose value a change moves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassChange {
    pub key: String,
    pub label: String,
    pub before: InformationClass,
    pub after: InformationClass,
}

/// The class groups `after` changes against `before`, each read as
/// [`class_in`] reads it (a derived class follows its source).
#[must_use]
pub fn class_changes(
    definition: &Definition,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Vec<ClassChange> {
    classes_in(definition, before)
        .into_iter()
        .zip(classes_in(definition, after))
        .filter(|((_, _, old), (_, _, new))| old != new)
        .map(|((key, label, before), (_, _, after))| ClassChange {
            key,
            label,
            before,
            after,
        })
        .collect()
}

/// Whether a change needs a second person (CLS-01.7): it moves a class
/// from or to V3.
#[must_use]
pub fn needs_four_eyes(changes: &[ClassChange]) -> bool {
    changes
        .iter()
        .any(|change| change.before == InformationClass::V3 || change.after == InformationClass::V3)
}

/// Every confidentiality class of `values`, by key and label in the order
/// of `definition` (CLS-01.6, CLS-01.8: groups are data of the definition).
#[must_use]
pub fn classes_in(definition: &Definition, values: &Map<String, Value>) -> Vec<(String, String, InformationClass)> {
    definition
        .fields
        .iter()
        .filter(|field| matches!(field.kind, FieldType::Confidentiality { .. }))
        .map(|field| {
            (
                field.key.clone(),
                field.label.clone(),
                class_in(definition, values, &field.key),
            )
        })
        .collect()
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

fn check_value(field: &Field, value: &Value) -> Result<Value, String> {
    match &field.kind {
        FieldType::Text { max_length } => {
            let text = value.as_str().ok_or("is text")?.trim();
            let most = max_length.unwrap_or(MAX_TEXT);
            if text.chars().count() > most {
                return Err(format!("has at most {most} characters"));
            }
            Ok(Value::String(text.to_owned()))
        }
        FieldType::Select { options } | FieldType::Confidentiality { options, .. } => {
            let text = value.as_str().ok_or("is one of the options")?;
            if matches!(field.kind, FieldType::Confidentiality { .. }) && text == InformationClass::V4.label() {
                return Err("V4 is never processed by the platform".to_owned());
            }
            if options.iter().any(|option| option == text) {
                Ok(Value::String(text.to_owned()))
            } else {
                Err(format!("is one of {}", options.join(", ")))
            }
        }
        FieldType::OrgUnit => value
            .as_u64()
            .filter(|id| *id > 0)
            .map(Value::from)
            .ok_or_else(|| "is an organisation unit's id".to_owned()),
        FieldType::Stakeholders => check_stakeholders(value),
    }
}

fn check_stakeholders(value: &Value) -> Result<Value, String> {
    let entries: Vec<Stakeholder> =
        serde_json::from_value(value.clone()).map_err(|_| "is a list of {person or unit, role}".to_owned())?;
    if entries.len() > MAX_STAKEHOLDERS {
        return Err(format!("has at most {MAX_STAKEHOLDERS} entries"));
    }
    let mut seen = BTreeSet::new();
    let mut checked = Vec::with_capacity(entries.len());
    for entry in entries {
        let role = entry.role.trim().to_owned();
        if role.is_empty() || role.chars().count() > MAX_TEXT {
            return Err(format!("a role has 1 to {MAX_TEXT} characters"));
        }
        if matches!(entry.party, Party::Person(0) | Party::Unit(0)) {
            return Err("names a person or unit by its id".to_owned());
        }
        if !seen.insert((entry.party.clone(), role.clone())) {
            return Err("names the same party in the same role twice".to_owned());
        }
        checked.push(Stakeholder {
            party: entry.party,
            role,
        });
    }
    serde_json::to_value(checked).map_err(|error| error.to_string())
}

/// The entity's confidentiality class in field `field`, V2 when none is
/// stored.
#[must_use]
pub fn class_of(values: &Map<String, Value>, field: &str) -> InformationClass {
    values
        .get(field)
        .and_then(Value::as_str)
        .and_then(|text| text.parse().ok())
        .unwrap_or_default()
}

/// The owning team's unit id, when one is stored.
#[must_use]
pub fn owner_of(values: &Map<String, Value>) -> Option<u64> {
    values.get(OWNER_FIELD).and_then(Value::as_u64)
}

/// The stakeholders stored in field `key` (none when the value is absent
/// or another shape).
#[must_use]
pub fn stakeholders_of(values: &Map<String, Value>, key: &str) -> Vec<Stakeholder> {
    values
        .get(key)
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "meta_tests.rs"]
mod tests;
