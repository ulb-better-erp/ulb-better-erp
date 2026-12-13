use serde_json::{Map, Value, json};
use ulb_core::InformationClass;

use super::*;

fn map(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("no map: {other}"),
    }
}

fn definition_with(extra: Value) -> Definition {
    let mut definition: Value = serde_json::from_str(DEFINITION).unwrap();
    definition["fields"].as_array_mut().unwrap().push(extra);
    parse(&definition.to_string()).unwrap()
}

#[test]
fn the_bundled_definition_reads() {
    let definition = bundled().unwrap();
    assert_eq!(definition.name, "catalog-entity-meta");
    let keys: Vec<&str> = definition.fields.iter().map(|field| field.key.as_str()).collect();
    assert_eq!(keys, [CLASS_FIELD, OWNER_FIELD, "stakeholders"]);
}

#[test]
fn defaults_fill_what_is_missing_and_empty_values_remove_a_field() {
    let definition = bundled().unwrap();
    assert_eq!(
        check(&definition, &Map::new()).unwrap(),
        map(json!({ "information_class": "V2" }))
    );
    let given = map(json!({ "information_class": "V3", "owning_unit": 7, "stakeholders": [] }));
    assert_eq!(
        check(&definition, &given).unwrap(),
        map(json!({ "information_class": "V3", "owning_unit": 7 }))
    );
    let blank = map(json!({ "owning_unit": 7, "information_class": "  " }));
    assert_eq!(
        check(&definition, &blank).unwrap(),
        map(json!({ "information_class": "V2", "owning_unit": 7 })),
        "blank text is empty, so the default fills it"
    );
    let cleared = map(json!({ "owning_unit": null }));
    assert_eq!(
        check(&definition, &cleared).unwrap(),
        map(json!({ "information_class": "V2" }))
    );
}

#[test]
fn a_new_field_in_the_definition_is_taken_without_code() {
    let definition =
        definition_with(json!({ "key": "betriebszeit", "label": "Betriebszeit", "type": "text", "max_length": 20 }));
    let values = check(&definition, &map(json!({ "betriebszeit": "  Mo-Fr 8-18  " }))).unwrap();
    assert_eq!(values["betriebszeit"], "Mo-Fr 8-18");
    let refused = check(&definition, &map(json!({ "betriebszeit": "x".repeat(21) }))).unwrap_err();
    assert_eq!(refused, [Refusal::new("betriebszeit", "has at most 20 characters")]);
    let exactly = check(&definition, &map(json!({ "betriebszeit": "x".repeat(20) })));
    assert!(exactly.is_ok(), "the limit itself is allowed");
    let selected =
        definition_with(json!({ "key": "kritisch", "label": "Kritisch", "type": "select", "options": ["ja", "nein"] }));
    assert!(check(&selected, &map(json!({ "kritisch": "ja" }))).is_ok());
    let required = definition_with(
        json!({ "key": "betrieb", "label": "Betrieb", "type": "select", "options": ["a"], "required": true }),
    );
    assert_eq!(
        check(&required, &Map::new()).unwrap_err(),
        [Refusal::new("betrieb", "is required")],
        "a required field without default is refused when missing"
    );
    assert_eq!(
        check(&selected, &map(json!({ "kritisch": "vielleicht" }))).unwrap_err(),
        [Refusal::new("kritisch", "is one of ja, nein")]
    );
}

#[test]
fn v4_is_refused_as_a_value_and_as_an_option() {
    let definition = bundled().unwrap();
    assert_eq!(
        check(&definition, &map(json!({ "information_class": "V4" }))).unwrap_err(),
        [Refusal::new(CLASS_FIELD, "V4 is never processed by the platform")]
    );
    let mut with_v4: Value = serde_json::from_str(DEFINITION).unwrap();
    with_v4["fields"][0]["options"] = json!(["V1", "V2", "V3", "V4"]);
    assert_eq!(
        parse(&with_v4.to_string()),
        Err("V4 is never processed: no option V4".to_owned())
    );
}

#[test]
fn values_of_the_wrong_shape_are_refused_with_their_field() {
    let definition = bundled().unwrap();
    let input = map(json!({
        "information_class": 2,
        "owning_unit": "Web",
        "stakeholders": [{ "person": 3 }],
        "colour": "red",
    }));
    let refusals = check(&definition, &input).unwrap_err();
    let fields: Vec<&str> = refusals.iter().map(|refusal| refusal.field.as_str()).collect();
    assert_eq!(fields, ["colour", CLASS_FIELD, OWNER_FIELD, "stakeholders"]);
    assert_eq!(refusals[0].message, "is no field of the definition");
    assert_eq!(
        check(&definition, &map(json!({ "owning_unit": 0 }))).unwrap_err()[0].message,
        "is an organisation unit's id"
    );
}

fn stakeholders(value: &Value) -> Result<Map<String, Value>, Vec<Refusal>> {
    check(&bundled().unwrap(), &map(json!({ "stakeholders": value })))
}

fn message(value: &Value) -> String {
    stakeholders(value).unwrap_err()[0].message.clone()
}

#[test]
fn stakeholders_are_persons_or_units_with_a_role() {
    let values = stakeholders(&json!([
        { "person": 4, "role": "  Fachverantwortung " },
        { "unit": 9, "role": "Betrieb" },
        { "person": 4, "role": "Ansprechperson" },
    ]))
    .unwrap();
    assert_eq!(
        stakeholders_of(&values, "stakeholders"),
        [
            Stakeholder {
                party: Party::Person(4),
                role: "Fachverantwortung".into()
            },
            Stakeholder {
                party: Party::Unit(9),
                role: "Betrieb".into()
            },
            Stakeholder {
                party: Party::Person(4),
                role: "Ansprechperson".into()
            },
        ]
    );
}

#[test]
fn stakeholders_of_another_shape_are_refused() {
    assert_eq!(
        message(&json!([{ "person": 4, "role": " " }])),
        format!("a role has 1 to {MAX_TEXT} characters")
    );
    assert_eq!(
        message(&json!([{ "person": 4, "role": "x".repeat(MAX_TEXT + 1) }])),
        format!("a role has 1 to {MAX_TEXT} characters")
    );
    assert!(stakeholders(&json!([{ "person": 4, "role": "x".repeat(MAX_TEXT) }])).is_ok());
    assert_eq!(
        message(&json!([{ "unit": 0, "role": "a" }])),
        "names a person or unit by its id"
    );
    assert_eq!(
        message(&json!([{ "person": 0, "role": "a" }])),
        "names a person or unit by its id"
    );
    assert_eq!(
        message(&json!([{ "unit": 1, "role": "a" }, { "unit": 1, "role": "a" }])),
        "names the same party in the same role twice"
    );
    assert_eq!(
        message(&json!([{ "group": 1, "role": "a" }])),
        "is a list of {person or unit, role}"
    );
}

#[test]
fn stakeholders_are_limited() {
    let many: Vec<Value> = (1..=MAX_STAKEHOLDERS as u64 + 1)
        .map(|id| json!({ "unit": id, "role": "a" }))
        .collect();
    assert_eq!(message(&json!(many)), format!("has at most {MAX_STAKEHOLDERS} entries"));
    let most: Vec<Value> = (1..=MAX_STAKEHOLDERS as u64)
        .map(|id| json!({ "unit": id, "role": "a" }))
        .collect();
    assert!(stakeholders(&json!(most)).is_ok());
}

#[test]
fn class_owner_and_stakeholders_are_read_back() {
    assert_eq!(class_of(&Map::new()), InformationClass::V2);
    assert_eq!(
        class_of(&map(json!({ "information_class": "V3" }))),
        InformationClass::V3
    );
    assert_eq!(
        class_of(&map(json!({ "information_class": "V9" }))),
        InformationClass::V2
    );
    assert_eq!(owner_of(&map(json!({ "owning_unit": 5 }))), Some(5));
    assert_eq!(owner_of(&Map::new()), None);
    assert_eq!(
        stakeholders_of(&map(json!({ "stakeholders": "x" })), "stakeholders"),
        []
    );
}

fn refused(definition: &Value) -> String {
    parse(&definition.to_string()).unwrap_err()
}

#[test]
fn a_definition_that_breaks_the_rules_is_refused() {
    let class =
        json!({ "key": "information_class", "label": "K", "type": "select", "options": ["V2"], "required": true });
    assert!(parse(&with(&json!([class.clone()])).to_string()).is_ok());
    assert_eq!(refused(&with(&json!([]))), "the field information_class is required");
    assert_eq!(
        refused(&with(
            &json!([class.clone(), { "key": "Gross", "label": "G", "type": "text" }])
        )),
        "field key \"Gross\" is not snake_case"
    );
    assert_eq!(
        refused(&with(
            &json!([class.clone(), { "key": "a", "label": "A", "type": "text" }, { "key": "a", "label": "B", "type": "text" }])
        )),
        "field a is defined twice"
    );
    assert_eq!(
        refused(&with(
            &json!([class.clone(), { "key": "s", "label": "S", "type": "select", "options": [] }])
        )),
        "field s offers no option"
    );
    assert_eq!(
        refused(&with(
            &json!([class.clone(), { "key": "s", "label": "S", "type": "select", "options": ["a"], "default": "b" }])
        )),
        "field s: the default is no option"
    );
}

fn class_field() -> Value {
    json!({ "key": "information_class", "label": "K", "type": "select", "options": ["V2"], "required": true })
}

fn with(fields: &Value) -> Value {
    json!({ "name": "x", "label": "X", "fields": fields })
}

#[test]
fn the_class_field_is_a_required_select_of_classes() {
    let class = class_field();
    let mut optional = class.clone();
    optional["required"] = json!(false);
    assert_eq!(refused(&with(&json!([optional]))), "information_class is required");
    assert_eq!(
        refused(&with(
            &json!([{ "key": "information_class", "label": "K", "type": "text", "required": true }])
        )),
        "information_class is a select"
    );
    let mut unknown = class;
    unknown["options"] = json!(["geheim"]);
    assert_eq!(
        refused(&with(&json!([unknown]))),
        "information_class: \"geheim\" is no information class"
    );
    assert!(refused(&json!({ "name": "x" })).contains("missing field"));
}

#[test]
fn keys_are_snake_case_up_to_63_characters() {
    assert!(is_key("a"));
    assert!(is_key("owning_unit_2"));
    assert!(is_key(&"a".repeat(63)));
    assert!(!is_key(&"a".repeat(64)));
    assert!(!is_key(""));
    assert!(!is_key("2a"));
    assert!(!is_key("a-b"));
    assert!(!is_key("_a"));
}
