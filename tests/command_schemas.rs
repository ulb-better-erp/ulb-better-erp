//! The input schemas of every registered command, as MCP clients get them
//! in `tools/list`: each property says what it takes, so no schema hands a
//! client a property it cannot fill (a `null` or empty property schema).

use serde_json::Value;

/// The keywords of which a property schema names at least one.
const DESCRIBING: [&str; 7] = ["type", "enum", "const", "anyOf", "oneOf", "allOf", "$ref"];

/// Problems of a schema and its nested properties and items, with their place.
fn problems(place: &str, schema: &Value, found: &mut Vec<String>) {
    let Some(object) = schema.as_object() else {
        found.push(format!("{place}: not a schema object: {schema}"));
        return;
    };
    if !DESCRIBING.iter().any(|keyword| object.contains_key(*keyword)) {
        found.push(format!("{place}: names no type: {schema}"));
    }
    for (name, property) in object
        .get("properties")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        problems(&format!("{place}.{name}"), property, found);
    }
    if let Some(items) = object.get("items") {
        problems(&format!("{place}[]"), items, found);
    }
}

#[test]
fn every_property_of_every_command_says_what_it_takes() {
    let mut found = Vec::new();
    let commands = app::registry::commands();
    assert!(commands.len() > 20, "{} commands", commands.len());
    for command in commands {
        problems(command.name, &(command.input_schema)(), &mut found);
    }
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn a_property_without_a_type_is_found() {
    let mut found = Vec::new();
    let schema = serde_json::json!({
        "type": "object",
        "properties": { "keys": { "type": "array", "items": null }, "name": {} },
    });
    problems("x", &schema, &mut found);
    assert_eq!(found.len(), 2, "{found:?}");
}
