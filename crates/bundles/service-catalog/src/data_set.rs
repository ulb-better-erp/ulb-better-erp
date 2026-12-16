//! The service core data set, version 2.4 (Kerndatensatz Service; SVC-02,
//! SVC-08, #292): a field table kept as data, so that a field, its help
//! text or the decision point from which it is mandatory changes without
//! code. The bundled table is `fixtures/core-data-set.json`, written once by
//! hand from the data set's description (element, API label, type, list
//! values, help text); the doctype engine (bundle 23) can take the same file
//! over once it exists.
//!
//! Field types follow the data set: free text (`text`, `long_text`), a
//! closed list (`closed_list`, one value or several), an open suggestion
//! list (`open_list`, free values) and fields the platform sets (`auto`:
//! the service's id and its status, which follows from the phase).
//!
//! `mandatory_from` is the decision point from which a field must be filled:
//! 0 when a draft is created, 1 to 4 at the decision point after phase 1 to
//! 4 (`crate::phase`). A field without it is never mandatory.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::phase::LAST_POINT;

/// The bundled field table.
pub const DEFINITION: &str = include_str!("../fixtures/core-data-set.json");

/// Longest text of a field without its own `max_length`.
pub const MAX_TEXT: usize = 1000;

/// Longest entry of an open list.
pub const MAX_ENTRY: usize = 100;

/// Most entries of a list field.
pub const MAX_ENTRIES: usize = 30;

/// A field's type and what it allows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FieldType {
    /// Set by the platform, never by input.
    Auto,
    /// One line of text.
    Text {
        #[serde(default)]
        max_length: Option<usize>,
    },
    /// Text with line breaks.
    LongText {
        #[serde(default)]
        max_length: Option<usize>,
    },
    /// Values from `options` only: one, or several when `multiple`.
    ClosedList {
        options: Vec<String>,
        #[serde(default)]
        multiple: bool,
    },
    /// Free values, suggested from what other services use.
    OpenList,
}

/// One field of the table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    /// The element's number in the data set, such as `1.3`.
    pub element: String,
    /// The data set's section, such as `Beschreibung`.
    pub section: String,
    /// The API label, such as `name`: the key of the record and of the API.
    pub key: String,
    /// The German label of the form.
    pub label: String,
    #[serde(flatten)]
    pub kind: FieldType,
    /// The help text of the form.
    pub help: String,
    /// The decision point from which the field must be filled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mandatory_from: Option<u8>,
    /// The value of a new draft.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// Internal information: never sent through the API.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub internal: bool,
}

impl Field {
    /// Whether the field must be filled at decision point `point`.
    #[must_use]
    pub fn mandatory_at(&self, point: u8) -> bool {
        self.mandatory_from.is_some_and(|from| from <= point)
    }

    fn max_length(&self) -> usize {
        match self.kind {
            FieldType::Text { max_length } | FieldType::LongText { max_length } => max_length.unwrap_or(MAX_TEXT),
            _ => MAX_ENTRY,
        }
    }
}

/// The field table: its fields in the order the form shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Definition {
    pub name: String,
    pub version: String,
    pub fields: Vec<Field>,
}

impl Definition {
    /// The field with API label `key`.
    #[must_use]
    pub fn field(&self, key: &str) -> Option<&Field> {
        self.fields.iter().find(|field| field.key == key)
    }

    /// The API labels in the table's order.
    #[must_use]
    pub fn keys(&self) -> Vec<&str> {
        self.fields.iter().map(|field| field.key.as_str()).collect()
    }
}

/// A value the check refused, with the field it belongs to.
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

/// An API label: ASCII letters and digits, starting with a lower-case letter.
fn is_key(key: &str) -> bool {
    key.len() <= 40
        && key.bytes().next().is_some_and(|byte| byte.is_ascii_lowercase())
        && key.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

/// Reads and checks a field table.
///
/// # Errors
///
/// Text that is no table, a bad or repeated API label, an empty label,
/// section or help text, a decision point after the last, a mandatory or
/// defaulted `auto` field, a closed list without options or with one twice,
/// or a default its own field refuses.
pub fn parse(text: &str) -> Result<Definition, String> {
    let definition: Definition = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let mut seen = BTreeSet::new();
    for field in &definition.fields {
        let key = &field.key;
        if !is_key(key) {
            return Err(format!("{key:?} is no API label"));
        }
        if !seen.insert(key.as_str()) {
            return Err(format!("{key}: listed twice"));
        }
        if field.label.trim().is_empty() || field.section.trim().is_empty() || field.help.trim().is_empty() {
            return Err(format!("{key}: label, section and help text are needed"));
        }
        if field.mandatory_from.is_some_and(|point| point > LAST_POINT) {
            return Err(format!("{key}: decision points run from 0 to {LAST_POINT}"));
        }
        if let FieldType::ClosedList { options, .. } = &field.kind {
            let distinct: BTreeSet<&String> = options.iter().collect();
            if options.is_empty() || distinct.len() != options.len() {
                return Err(format!("{key}: a closed list needs distinct options"));
            }
        }
        if field.kind == FieldType::Auto && (field.mandatory_from.is_some() || field.default.is_some()) {
            return Err(format!(
                "{key}: the platform sets it, so it has no default and is never mandatory"
            ));
        }
        if let Some(default) = &field.default {
            check_value(field, default).map_err(|message| format!("{key}: default {message}"))?;
        }
    }
    Ok(definition)
}

/// The bundled table.
///
/// # Errors
///
/// When the bundled file is broken (a test pins that it is not).
pub fn bundled() -> Result<Definition, String> {
    parse(DEFINITION)
}

/// Checks `input` against the table and returns the values to store: text
/// trimmed, empty values dropped. Refuses unknown fields and fields the
/// platform sets.
///
/// # Errors
///
/// Every value it refuses, with its field.
pub fn check(definition: &Definition, input: &Map<String, Value>) -> Result<Map<String, Value>, Vec<Refusal>> {
    let mut refusals = Vec::new();
    for key in input.keys() {
        match definition.field(key) {
            None => refusals.push(Refusal::new(key, "is no field of the core data set")),
            Some(field) if field.kind == FieldType::Auto => {
                refusals.push(Refusal::new(key, "is set by the platform"));
            }
            Some(_) => {}
        }
    }
    let mut values = Map::new();
    for field in &definition.fields {
        let Some(value) = input.get(&field.key) else {
            continue;
        };
        if field.kind == FieldType::Auto || is_empty(value) {
            continue;
        }
        match check_value(field, value) {
            Ok(value) => {
                values.insert(field.key.clone(), value);
            }
            Err(message) => refusals.push(Refusal::new(&field.key, message)),
        }
    }
    if refusals.is_empty() { Ok(values) } else { Err(refusals) }
}

/// The values of a new draft: the defaults, then `input` over them.
#[must_use]
pub fn with_defaults(definition: &Definition, input: &Map<String, Value>) -> Map<String, Value> {
    let mut values = Map::new();
    for field in &definition.fields {
        if let Some(value) = input.get(&field.key).or(field.default.as_ref()) {
            values.insert(field.key.clone(), value.clone());
        }
    }
    values
}

/// The fields mandatory at decision point `point` that `values` leaves
/// empty, in the table's order: a draft passes the point only when this
/// is empty (#292). Point 0 is the creation of a draft.
#[must_use]
pub fn missing<'a>(definition: &'a Definition, values: &Map<String, Value>, point: u8) -> Vec<&'a Field> {
    definition
        .fields
        .iter()
        .filter(|field| field.mandatory_at(point) && values.get(&field.key).is_none_or(is_empty))
        .collect()
}

/// Whether a value counts as not filled.
#[must_use]
pub fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty(),
        _ => false,
    }
}

fn check_text(field: &Field, value: &Value, lines: bool) -> Result<Value, String> {
    let text = value.as_str().ok_or("must be text")?.trim();
    if text.chars().count() > field.max_length() {
        return Err(format!("is longer than {} characters", field.max_length()));
    }
    if text
        .chars()
        .any(|char| char.is_control() && !(lines && (char == '\n' || char == '\t')))
    {
        return Err("holds a control character".to_owned());
    }
    Ok(Value::String(text.to_owned()))
}

fn check_list(value: &Value, allowed: Option<&[String]>) -> Result<Value, String> {
    let items = value.as_array().ok_or("must be a list")?;
    if items.len() > MAX_ENTRIES {
        return Err(format!("has more than {MAX_ENTRIES} entries"));
    }
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in items {
        let entry = item.as_str().ok_or("must be a list of texts")?.trim();
        if entry.is_empty() || entry.chars().count() > MAX_ENTRY || entry.chars().any(char::is_control) {
            return Err(format!("entries are 1 to {MAX_ENTRY} characters of one line"));
        }
        if allowed.is_some_and(|options| !options.iter().any(|option| option == entry)) {
            return Err(format!("{entry:?} is no option"));
        }
        if !seen.insert(entry.to_owned()) {
            return Err(format!("{entry:?} is listed twice"));
        }
        out.push(Value::String(entry.to_owned()));
    }
    Ok(Value::Array(out))
}

fn check_value(field: &Field, value: &Value) -> Result<Value, String> {
    match &field.kind {
        FieldType::Auto => Err("is set by the platform".to_owned()),
        FieldType::Text { .. } => check_text(field, value, false),
        FieldType::LongText { .. } => check_text(field, value, true),
        FieldType::ClosedList {
            options,
            multiple: true,
        } => check_list(value, Some(options)),
        FieldType::ClosedList {
            options,
            multiple: false,
        } => {
            let text = value.as_str().ok_or("must be one option")?;
            if options.iter().any(|option| option == text) {
                Ok(Value::String(text.to_owned()))
            } else {
                Err(format!("{text:?} is no option"))
            }
        }
        FieldType::OpenList => check_list(value, None),
    }
}
