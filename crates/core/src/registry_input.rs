//! Checks a command's input against its JSON Schema (#882). Both doors
//! (REST and MCP) call it through the dispatcher before the command runs,
//! so every constraint a schema declares is enforced, not documentation.
//!
//! Enforced: `type`, `enum`, `const`, `pattern`, `minLength`, `maxLength`,
//! `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, `items`,
//! `minItems`, `maxItems`, `uniqueItems`, `properties`, `required`,
//! `additionalProperties`. Annotations only: `title`, `description`,
//! `default`, `examples`, `format`, `readOnly`, `writeOnly`, `deprecated`,
//! `$comment`, `contentEncoding`, `contentMediaType` (annotations in JSON
//! Schema 2020-12; the command decodes and checks such content itself).
//! Any other keyword is refused at start by [`schema_problems`].

use serde_json::{Map, Value};

/// One violated rule: the field (dotted path, list positions as numbers,
/// such as `items.0.key`) and a message in German, as the interface speaks,
/// that names the rule but never the given value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputError {
    /// Dotted path of the field.
    pub field: String,
    /// What the field must be.
    pub message: String,
}

/// Keywords the check enforces.
const ENFORCED: [&str; 17] = [
    "type",
    "enum",
    "const",
    "pattern",
    "minLength",
    "maxLength",
    "minimum",
    "maximum",
    "exclusiveMinimum",
    "exclusiveMaximum",
    "items",
    "minItems",
    "maxItems",
    "uniqueItems",
    "properties",
    "required",
    "additionalProperties",
];

/// Keywords that only describe; their values are no schema.
const ANNOTATIONS: [&str; 11] = [
    "title",
    "description",
    "default",
    "examples",
    "format",
    "readOnly",
    "writeOnly",
    "deprecated",
    "$comment",
    "contentEncoding",
    "contentMediaType",
];

/// Every rule of `schema` that `input` breaks, in field order.
#[must_use]
pub fn input_errors(schema: &Value, input: &Map<String, Value>) -> Vec<InputError> {
    let mut errors = Vec::new();
    check_object(schema, input, "", &mut errors);
    errors
}

/// What makes `schema` unenforceable: a keyword the checker does not know
/// and a `pattern` that does not compile, each with its JSON pointer.
#[must_use]
pub fn schema_problems(schema: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    walk_schema(schema, "", &mut problems);
    problems
}

fn walk_schema(schema: &Value, pointer: &str, problems: &mut Vec<String>) {
    let Some(keywords) = schema.as_object() else {
        return;
    };
    for (keyword, value) in keywords {
        if !ENFORCED.contains(&keyword.as_str()) && !ANNOTATIONS.contains(&keyword.as_str()) {
            problems.push(format!("`{pointer}/{keyword}` is not enforced"));
        }
        // The root and its own properties declare their type as
        // `check_schema` demands (`InvalidSchema`, `UntypedProperty`).
        let checked_elsewhere = keyword == "type" && (pointer.is_empty() || is_top_property(pointer));
        if !checked_elsewhere && !has_shape(keyword, value) {
            problems.push(format!("`{pointer}/{keyword}` has a value of the wrong kind"));
        }
        match keyword.as_str() {
            "uniqueItems" if value == &Value::Bool(true) && !keywords.contains_key("maxItems") => {
                // The check compares every pair; only a bounded list is cheap.
                problems.push(format!("`{pointer}/uniqueItems` needs `maxItems`"));
            }
            "pattern" => {
                if value.as_str().is_none_or(|pattern| regex::Regex::new(pattern).is_err()) {
                    problems.push(format!("`{pointer}/pattern` does not compile"));
                }
            }
            "items" | "additionalProperties" => walk_schema(value, &format!("{pointer}/{keyword}"), problems),
            "properties" => {
                for (name, property) in value.as_object().into_iter().flatten() {
                    walk_schema(property, &format!("{pointer}/properties/{name}"), problems);
                }
            }
            _ => {}
        }
    }
}

/// Whether `pointer` names a property of the input object itself.
fn is_top_property(pointer: &str) -> bool {
    pointer
        .strip_prefix("/properties/")
        .is_some_and(|name| !name.contains('/'))
}

/// Whether `value` is of the kind `keyword` takes, so the check can enforce
/// it (a tuple `items` or a fractional `maxLength` would silently pass).
fn has_shape(keyword: &str, value: &Value) -> bool {
    match keyword {
        "minLength" | "maxLength" | "minItems" | "maxItems" => value.is_u64(),
        "minimum" | "maximum" | "exclusiveMinimum" | "exclusiveMaximum" => value.is_number(),
        "uniqueItems" => value.is_boolean(),
        "enum" | "required" => value.is_array(),
        "items" | "properties" => value.is_object(),
        "additionalProperties" => value.is_object() || value.is_boolean(),
        "type" => {
            let known = |name: &Value| {
                ["string", "integer", "number", "boolean", "object", "array", "null"]
                    .contains(&name.as_str().unwrap_or_default())
            };
            value
                .as_array()
                .map_or_else(|| known(value), |names| !names.is_empty() && names.iter().all(known))
        }
        _ => true,
    }
}

/// The dotted path of `key` under `parent`.
fn child(parent: &str, key: &str) -> String {
    if parent.is_empty() {
        key.to_owned()
    } else {
        format!("{parent}.{key}")
    }
}

fn check_object(schema: &Value, object: &Map<String, Value>, field: &str, errors: &mut Vec<InputError>) {
    let properties = schema.get("properties").and_then(Value::as_object);
    for name in schema.get("required").and_then(Value::as_array).into_iter().flatten() {
        if let Some(name) = name.as_str()
            && !object.contains_key(name)
        {
            errors.push(error(&child(field, name), "fehlt."));
        }
    }
    for (name, value) in object {
        let path = child(field, name);
        match (
            properties.and_then(|props| props.get(name)),
            schema.get("additionalProperties"),
        ) {
            (Some(property), _) => check_value(property, value, &path, field.is_empty(), errors),
            (None, Some(Value::Bool(false))) => errors.push(error(&path, "ist unbekannt.")),
            (None, Some(extra @ Value::Object(_))) => check_value(extra, value, &path, field.is_empty(), errors),
            (None, _) => {}
        }
    }
}

fn error(field: &str, rule: &str) -> InputError {
    InputError {
        field: field.to_owned(),
        message: format!("Das Feld „{field}“ {rule}"),
    }
}

/// The names in `"type"`; empty when the schema declares none.
fn types(schema: &Value) -> Vec<&str> {
    match schema.get("type") {
        Some(Value::String(name)) => vec![name.as_str()],
        Some(Value::Array(names)) => names.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// How a message names the JSON type `name`.
fn type_name(name: &str) -> &'static str {
    match name {
        "string" => "Text",
        "integer" => "eine ganze Zahl",
        "number" => "eine Zahl",
        "boolean" => "wahr oder falsch",
        "object" => "ein Objekt",
        "array" => "eine Liste",
        _ => "leer",
    }
}

/// Whether `value` is of the JSON type `name`.
fn is_type(value: &Value, name: &str) -> bool {
    match name {
        "string" => value.is_string(),
        "integer" => value.is_i64() || value.is_u64(),
        "number" => value.is_number(),
        "boolean" => value.is_boolean(),
        "object" => value.is_object(),
        "array" => value.is_array(),
        "null" => value.is_null(),
        _ => false,
    }
}

/// `top` is set for a field of the input object itself, the only place a
/// REST path or query value lands.
fn check_value(schema: &Value, value: &Value, field: &str, top: bool, errors: &mut Vec<InputError>) {
    let declared = types(schema);
    // REST turns a path or query value of digits into a number
    // (`rest_input`): where only text fits, it counts as its digits.
    let digits = value
        .as_u64()
        .filter(|_| {
            top && declared.contains(&"string") && !declared.contains(&"integer") && !declared.contains(&"number")
        })
        .map(|number| Value::String(number.to_string()));
    let value = digits.as_ref().unwrap_or(value);
    // REST turns blank text into null (the framework trims strings and
    // empties them to null). An empty field is the command's to name in its
    // own words, alike on both doors, so null and blank text pass here.
    if value.is_null() && !declared.contains(&"null")
        || value.as_str().is_some_and(|text| text.trim().is_empty())
            && (declared.is_empty() || declared.contains(&"string"))
    {
        return;
    }
    if !declared.is_empty() && !declared.iter().any(|name| is_type(value, name)) {
        let names: Vec<&str> = declared.iter().map(|name| type_name(name)).collect();
        errors.push(error(field, &format!("muss {} sein.", names.join(" oder "))));
        return;
    }
    if let Some(allowed) = schema.get("enum").and_then(Value::as_array)
        && !allowed.iter().any(|option| same(option, value))
    {
        errors.push(error(field, "hat keinen der erlaubten Werte."));
    }
    if let Some(expected) = schema.get("const")
        && !same(expected, value)
    {
        errors.push(error(field, "hat nicht den festen Wert."));
    }
    match value {
        Value::String(text) => check_text(schema, text, field, errors),
        Value::Number(number) => check_number(schema, number, field, errors),
        Value::Array(items) => check_items(schema, items, field, errors),
        Value::Object(object) => check_object(schema, object, field, errors),
        Value::Bool(_) | Value::Null => {}
    }
}

/// JSON equality where numbers compare by value (`1` equals `1.0`).
fn same(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Number(left), Value::Number(right)) => compare(left, right) == Some(std::cmp::Ordering::Equal),
        _ => left == right,
    }
}

fn limit(schema: &Value, keyword: &str) -> Option<usize> {
    schema
        .get(keyword)
        .and_then(Value::as_u64)
        .and_then(|limit| usize::try_from(limit).ok())
}

fn check_text(schema: &Value, text: &str, field: &str, errors: &mut Vec<InputError>) {
    let length = text.chars().count();
    if let Some(min) = limit(schema, "minLength")
        && length < min
    {
        errors.push(error(field, &format!("hat mindestens {min} Zeichen.")));
    }
    if let Some(max) = limit(schema, "maxLength")
        && length > max
    {
        errors.push(error(field, &format!("hat höchstens {max} Zeichen.")));
    }
    if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
        // A pattern that does not compile is refused at start
        // (`schema_problems`); here it refuses every value.
        if !regex::Regex::new(pattern).is_ok_and(|pattern| pattern.is_match(text)) {
            errors.push(error(field, "hat nicht das verlangte Format."));
        }
    }
}

/// Exact for whole numbers (also above 2^53), else as `f64`.
fn compare(left: &serde_json::Number, right: &serde_json::Number) -> Option<std::cmp::Ordering> {
    let whole = |number: &serde_json::Number| {
        number
            .as_i64()
            .map(i128::from)
            .or_else(|| number.as_u64().map(i128::from))
    };
    match (whole(left), whole(right)) {
        (Some(left), Some(right)) => Some(left.cmp(&right)),
        _ => left.as_f64()?.partial_cmp(&right.as_f64()?),
    }
}

fn check_number(schema: &Value, number: &serde_json::Number, field: &str, errors: &mut Vec<InputError>) {
    use std::cmp::Ordering::{Greater, Less};
    let bounds: [(&str, &[std::cmp::Ordering], &str); 4] = [
        ("minimum", &[Less], "ist mindestens"),
        ("maximum", &[Greater], "ist höchstens"),
        ("exclusiveMinimum", &[Less, std::cmp::Ordering::Equal], "ist größer als"),
        (
            "exclusiveMaximum",
            &[Greater, std::cmp::Ordering::Equal],
            "ist kleiner als",
        ),
    ];
    for (keyword, refused, rule) in bounds {
        let Some(Value::Number(bound)) = schema.get(keyword) else {
            continue;
        };
        if compare(number, bound).is_none_or(|order| refused.contains(&order)) {
            errors.push(error(field, &format!("{rule} {bound}.")));
        }
    }
}

fn check_items(schema: &Value, items: &[Value], field: &str, errors: &mut Vec<InputError>) {
    if let Some(min) = limit(schema, "minItems")
        && items.len() < min
    {
        errors.push(error(field, &format!("hat mindestens {min} Einträge.")));
    }
    if let Some(max) = limit(schema, "maxItems")
        && items.len() > max
    {
        errors.push(error(field, &format!("hat höchstens {max} Einträge.")));
    }
    // A list over `maxItems` is refused without comparing its pairs.
    if schema.get("uniqueItems") == Some(&Value::Bool(true))
        && limit(schema, "maxItems").is_some_and(|max| items.len() <= max)
        && items
            .iter()
            .enumerate()
            .any(|(index, item)| items[..index].iter().any(|earlier| same(earlier, item)))
    {
        errors.push(error(field, "enthält einen Eintrag doppelt."));
    }
    if let Some(item_schema) = schema.get("items") {
        for (index, item) in items.iter().enumerate() {
            check_value(item_schema, item, &child(field, &index.to_string()), false, errors);
        }
    }
}

#[cfg(test)]
#[path = "registry_input_tests.rs"]
mod tests;
