//! What the department records about an entity beside its
//! `catalog-info.yaml` (#338, CAT-04): fields defined as data in the shape
//! of a `DocType` (`okf/architecture/doctypes.md`), so a new field appears in
//! the form, the API and MCP without code. The bundled definition is
//! `fixtures/catalog-entity-meta.json`; the doctype engine (bundle 23)
//! takes the same file over once it exists.
//!
//! Field types: `text`, `select`, `org_unit` (an organisation unit's id)
//! and `stakeholders` (persons and units, each with a role). The field
//! `information_class` is required: V1 to V3; V4 is never processed.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use ulb_core::InformationClass;

/// The bundled definition.
pub const DEFINITION: &str = include_str!("../fixtures/catalog-entity-meta.json");

/// The field holding the entity's information class.
pub const CLASS_FIELD: &str = "information_class";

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
/// `information_class` select of V1 to V3 only.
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
        if let FieldType::Select { options } = &field.kind {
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
    check_class_field(&definition)?;
    Ok(definition)
}

fn check_class_field(definition: &Definition) -> Result<(), String> {
    let field = definition
        .fields
        .iter()
        .find(|field| field.key == CLASS_FIELD)
        .ok_or_else(|| format!("the field {CLASS_FIELD} is required"))?;
    let FieldType::Select { options } = &field.kind else {
        return Err(format!("{CLASS_FIELD} is a select"));
    };
    if !field.required {
        return Err(format!("{CLASS_FIELD} is required"));
    }
    for option in options {
        match option.parse::<InformationClass>() {
            Ok(InformationClass::V4) => return Err("V4 is never processed: no option V4".to_owned()),
            Ok(_) => {}
            Err(_) => return Err(format!("{CLASS_FIELD}: {option:?} is no information class")),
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
    if refusals.is_empty() { Ok(values) } else { Err(refusals) }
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
        FieldType::Select { options } => {
            let text = value.as_str().ok_or("is one of the options")?;
            if field.key == CLASS_FIELD && text == InformationClass::V4.label() {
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

/// The entity's class: its `information_class`, V2 when none is stored.
#[must_use]
pub fn class_of(values: &Map<String, Value>) -> InformationClass {
    values
        .get(CLASS_FIELD)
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
