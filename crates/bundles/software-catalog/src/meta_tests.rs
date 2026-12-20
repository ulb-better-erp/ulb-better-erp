use serde_json::{Map, Value, json};
use ulb_core::InformationClass;

use super::*;

fn map(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("no map: {other}"),
    }
}

const DATA_CLASS: &str = "confidentiality_data";
const CODE_CLASS: &str = "confidentiality_code";
const DOCS_CLASS: &str = "confidentiality_docs";
const KPI_CLASS: &str = "confidentiality_kpi";
const CLASS_FIELDS: [&str; 4] = [DATA_CLASS, CODE_CLASS, DOCS_CLASS, KPI_CLASS];

/// Values with every bundled confidentiality class `class`, and `rest`.
fn classes(class: &str, rest: Value) -> Map<String, Value> {
    let mut values = map(rest);
    for key in CLASS_FIELDS {
        values.insert(key.to_owned(), json!(class));
    }
    values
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
    assert_eq!(
        keys,
        [
            DATA_CLASS,
            CODE_CLASS,
            KPI_CLASS,
            DOCS_CLASS,
            OWNER_FIELD,
            "stakeholders"
        ]
    );
    assert_eq!(definition.governing(Governs::Entry), Some(CODE_CLASS));
    assert_eq!(definition.governing(Governs::Docs), Some(DOCS_CLASS));
    assert_eq!(definition.governing(Governs::Data), Some(DATA_CLASS));
    assert_eq!(definition.governing(Governs::Kpi), Some(KPI_CLASS));
}

#[test]
fn defaults_fill_what_is_missing_and_empty_values_remove_a_field() {
    let definition = bundled().unwrap();
    assert_eq!(check(&definition, &Map::new()).unwrap(), classes("V2", json!({})));
    let given = classes("V3", json!({ "owning_unit": 7, "stakeholders": [] }));
    assert_eq!(
        check(&definition, &given).unwrap(),
        classes("V3", json!({ "owning_unit": 7 }))
    );
    let blank = map(json!({ "owning_unit": 7, "confidentiality_code": "  ", "confidentiality_data": "V3" }));
    let mut expected = classes("V2", json!({ "owning_unit": 7 }));
    expected.insert(DATA_CLASS.to_owned(), json!("V3"));
    expected.insert(KPI_CLASS.to_owned(), json!("V3"));
    assert_eq!(
        check(&definition, &blank).unwrap(),
        expected,
        "blank text is empty, so the default fills it; each class on its own, the KPI class from the data class"
    );
    let cleared = map(json!({ "owning_unit": null }));
    assert_eq!(check(&definition, &cleared).unwrap(), classes("V2", json!({})));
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
    for key in CLASS_FIELDS {
        let index = definition.fields.iter().position(|field| field.key == key).unwrap();
        assert_eq!(
            check(&definition, &map(json!({ key: "V4" }))).unwrap_err(),
            [Refusal::new(key, "V4 is never processed by the platform")]
        );
        let mut with_v4: Value = serde_json::from_str(DEFINITION).unwrap();
        with_v4["fields"][index]["options"] = json!(["V1", "V2", "V3", "V4"]);
        assert_eq!(
            parse(&with_v4.to_string()),
            Err(format!("{key}: V4 is never processed, no option V4"))
        );
    }
}

#[test]
fn values_of_the_wrong_shape_are_refused_with_their_field() {
    let definition = bundled().unwrap();
    let input = map(json!({
        "confidentiality_code": 2,
        "owning_unit": "Web",
        "stakeholders": [{ "person": 3 }],
        "colour": "red",
    }));
    let refusals = check(&definition, &input).unwrap_err();
    let fields: Vec<&str> = refusals.iter().map(|refusal| refusal.field.as_str()).collect();
    assert_eq!(fields, ["colour", CODE_CLASS, OWNER_FIELD, "stakeholders"]);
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
    assert_eq!(class_of(&Map::new(), CODE_CLASS), InformationClass::V2);
    let values =
        map(json!({ "confidentiality_code": "V3", "confidentiality_docs": "V1", "confidentiality_data": "V9" }));
    assert_eq!(class_of(&values, CODE_CLASS), InformationClass::V3);
    assert_eq!(
        class_of(&values, DOCS_CLASS),
        InformationClass::V1,
        "each class on its own"
    );
    assert_eq!(
        class_of(&values, DATA_CLASS),
        InformationClass::V2,
        "no class: the default"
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
    let class = |extra: Value| {
        let mut fields = class_fields();
        fields.extend(extra.as_array().unwrap().iter().cloned());
        with(&Value::Array(fields))
    };
    assert!(parse(&class(json!([])).to_string()).is_ok());
    assert_eq!(
        refused(&with(&json!([]))),
        "a confidentiality field governing the entry is required"
    );
    assert_eq!(
        refused(&class(json!([{ "key": "Gross", "label": "G", "type": "text" }]))),
        "field key \"Gross\" is not snake_case"
    );
    assert_eq!(
        refused(&class(
            json!([{ "key": "a", "label": "A", "type": "text" }, { "key": "a", "label": "B", "type": "text" }])
        )),
        "field a is defined twice"
    );
    assert_eq!(
        refused(&class(
            json!([{ "key": "s", "label": "S", "type": "select", "options": [] }])
        )),
        "field s offers no option"
    );
    assert_eq!(
        refused(&class(
            json!([{ "key": "s", "label": "S", "type": "select", "options": ["a"], "default": "b" }])
        )),
        "field s: the default is no option"
    );
}

/// The bundled class fields, as a department would write them.
fn class_fields() -> Vec<Value> {
    [
        (DATA_CLASS, Some("data")),
        (CODE_CLASS, Some("entry")),
        (DOCS_CLASS, Some("docs")),
        (KPI_CLASS, Some("kpi")),
    ]
    .into_iter()
    .map(|(key, governs)| {
        let mut field =
            json!({ "key": key, "label": "K", "type": "confidentiality", "options": ["V2"], "required": true });
        if let Some(governs) = governs {
            field["governs"] = json!(governs);
        }
        field
    })
    .collect()
}

fn with(fields: &Value) -> Value {
    json!({ "name": "x", "label": "X", "fields": fields })
}

#[test]
fn the_class_field_is_a_required_select_of_classes() {
    for (index, key) in CLASS_FIELDS.into_iter().enumerate() {
        let changed = |change: &dyn Fn(&mut Value)| {
            let mut fields = class_fields();
            change(&mut fields[index]);
            refused(&with(&Value::Array(fields)))
        };
        assert_eq!(
            changed(&|field| field["required"] = json!(false)),
            format!("{key} is required")
        );
        assert_eq!(
            changed(&|field| field["options"] = json!(["geheim"])),
            format!("{key}: \"geheim\" is no confidentiality class")
        );
    }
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

#[test]
fn confidentiality_classes_are_data_of_the_definition() {
    // A department adds a class without code: it is checked like the others and kept.
    let definition = definition_with(json!({
        "key": "confidentiality_config", "label": "Konfiguration", "type": "confidentiality",
        "options": ["V1", "V2", "V3"], "default": "V1", "required": true
    }));
    let values = check(&definition, &map(json!({ "confidentiality_config": "V3" }))).unwrap();
    assert_eq!(class_of(&values, "confidentiality_config"), InformationClass::V3);
    assert_eq!(
        check(&definition, &map(json!({ "confidentiality_config": "V4" }))).unwrap_err(),
        [Refusal::new(
            "confidentiality_config",
            "V4 is never processed by the platform"
        )]
    );
    assert_eq!(
        definition.governing(Governs::Entry),
        Some(CODE_CLASS),
        "it governs nothing"
    );
}

#[test]
fn which_class_governs_entry_docs_and_data_is_data_too() {
    let governs = |fields: Vec<Value>| parse(&with(&Value::Array(fields)).to_string());
    let mut fields = class_fields();
    fields[0]["governs"] = json!("entry");
    assert_eq!(
        governs(fields).unwrap_err(),
        "only one confidentiality field governs the entry"
    );
    let mut fields = class_fields();
    fields[0]["governs"] = json!("docs");
    assert_eq!(
        governs(fields).unwrap_err(),
        "only one confidentiality field governs the docs"
    );
    let mut fields = class_fields();
    fields.push(json!({ "key": "data_again", "label": "K", "type": "confidentiality", "options": ["V2"], "required": true, "governs": "data" }));
    assert_eq!(
        governs(fields).unwrap_err(),
        "only one confidentiality field governs the data"
    );
    let mut fields = class_fields();
    fields[0].as_object_mut().unwrap().remove("governs");
    let without_data = governs(fields).unwrap();
    assert_eq!(
        without_data.governing(Governs::Data),
        None,
        "the data follow no other class: without a field every service is V2"
    );
    let mut fields = class_fields();
    fields[2].as_object_mut().unwrap().remove("governs");
    let without_docs = governs(fields).unwrap();
    assert_eq!(
        without_docs.governing(Governs::Docs),
        Some(CODE_CLASS),
        "docs follow the entry"
    );
    assert_eq!(without_docs.fields_governing(Governs::Docs), Vec::<&str>::new());
    let mut fields = class_fields();
    fields[1]["governs"] = json!("alles");
    assert!(governs(fields).unwrap_err().contains("unknown variant"));
}

#[test]
fn the_kpi_class_takes_the_data_class_unless_given() {
    let definition = bundled().unwrap();
    let data_only = map(json!({ "confidentiality_data": "V3" }));
    assert_eq!(check(&definition, &data_only).unwrap()[KPI_CLASS], json!("V3"));
    let both = map(json!({ "confidentiality_data": "V3", "confidentiality_kpi": "V1" }));
    assert_eq!(check(&definition, &both).unwrap()[KPI_CLASS], json!("V1"));
    assert_eq!(
        check(&definition, &map(json!({ "confidentiality_kpi": "V4" }))).unwrap_err(),
        [Refusal::new(KPI_CLASS, "V4 is never processed by the platform")]
    );
    assert_eq!(
        class_in(&definition, &data_only, KPI_CLASS),
        InformationClass::V3,
        "stored before the KPI class"
    );
    assert_eq!(class_in(&definition, &both, KPI_CLASS), InformationClass::V1);
    assert_eq!(class_in(&definition, &Map::new(), KPI_CLASS), InformationClass::V2);
    assert_eq!(class_in(&definition, &both, "unknown"), InformationClass::V2);
    let mut stored = data_only.clone();
    fill_derived(&definition, &mut stored);
    assert_eq!(stored[KPI_CLASS], json!("V3"));
    let mut kept = both.clone();
    fill_derived(&definition, &mut kept);
    assert_eq!(kept, both, "a given value stays");
}

#[test]
fn a_required_field_without_its_source_is_refused() {
    let mut definition: Value = serde_json::from_str(DEFINITION).unwrap();
    for field in definition["fields"].as_array_mut().unwrap() {
        if field["key"] == json!(DATA_CLASS) {
            field.as_object_mut().unwrap().remove("default");
            field["required"] = json!(true);
        }
    }
    let definition = parse(&definition.to_string()).unwrap();
    let refusals = check(&definition, &Map::new()).unwrap_err();
    assert_eq!(
        refusals,
        [Refusal::new(DATA_CLASS, "is required")],
        "only the source is named"
    );
    let mut optional: Value = serde_json::from_str(DEFINITION).unwrap();
    optional["fields"].as_array_mut().unwrap().push(json!({
        "key": "notes", "label": "N", "type": "text"
    }));
    optional["fields"].as_array_mut().unwrap().push(json!({
        "key": "notes_short", "label": "N", "type": "text", "default_from": "notes", "required": true
    }));
    let optional = parse(&optional.to_string()).unwrap();
    assert_eq!(
        check(&optional, &Map::new()).unwrap_err(),
        [Refusal::new("notes_short", "is required")]
    );
    let given = check(&optional, &map(json!({ "notes": "a" }))).unwrap();
    assert_eq!(given["notes_short"], json!("a"));
}

#[test]
fn default_from_names_another_field_of_its_type_that_takes_no_value_itself() {
    let base = || -> Value { serde_json::from_str(DEFINITION).unwrap() };
    let cases = [
        (
            json!({ "key": "x", "label": "X", "type": "text", "default": "a", "default_from": "y" }),
            "field x has a default and a default_from",
        ),
        (
            json!({ "key": "x", "label": "X", "type": "text", "default_from": "missing" }),
            "field x: default_from names no other field",
        ),
        (
            json!({ "key": "x", "label": "X", "type": "text", "default_from": "x" }),
            "field x: default_from names no other field",
        ),
        (
            json!({ "key": "x", "label": "X", "type": "text", "default_from": "owning_unit" }),
            "field x: default_from names a field of another type",
        ),
        (
            json!({ "key": "x", "label": "X", "type": "confidentiality", "options": ["V2"], "required": true, "default_from": KPI_CLASS }),
            "field x: default_from names a field that takes its own value from elsewhere",
        ),
    ];
    for (field, message) in cases {
        let mut definition = base();
        definition["fields"].as_array_mut().unwrap().push(field);
        assert_eq!(parse(&definition.to_string()).unwrap_err(), message);
    }
    let mut twice = base();
    twice["fields"].as_array_mut().unwrap().push(json!({
        "key": "kpi_again", "label": "K", "type": "confidentiality", "options": ["V2"], "required": true, "governs": "kpi"
    }));
    assert_eq!(
        parse(&twice.to_string()).unwrap_err(),
        "only one confidentiality field governs the KPIs"
    );
}

#[test]
fn a_further_class_field_is_read_listed_and_defaulted_without_code() {
    let definition = definition_with(json!({
        "key": "confidentiality_config", "label": "Konfiguration", "type": "confidentiality",
        "options": ["V1", "V2", "V3"], "default": "V3", "required": true
    }));
    let keys: Vec<String> = classes_in(&definition, &Map::new())
        .into_iter()
        .map(|(key, _, _)| key)
        .collect();
    assert_eq!(
        keys,
        [DATA_CLASS, CODE_CLASS, KPI_CLASS, DOCS_CLASS, "confidentiality_config"]
    );
    assert_eq!(
        classes_in(&definition, &Map::new()).last().cloned(),
        Some((
            "confidentiality_config".to_owned(),
            "Konfiguration".to_owned(),
            InformationClass::V3
        )),
        "its own default, not V2"
    );
    assert_eq!(
        check(&definition, &Map::new()).unwrap()["confidentiality_config"],
        json!("V3")
    );
    let set = map(json!({ "confidentiality_config": "V1" }));
    assert_eq!(
        class_in(&definition, &set, "confidentiality_config"),
        InformationClass::V1
    );
}

#[test]
fn a_derived_class_without_its_source_takes_the_sources_default() {
    let mut definition: Value = serde_json::from_str(DEFINITION).unwrap();
    for field in definition["fields"].as_array_mut().unwrap() {
        if field["key"] == json!(DATA_CLASS) {
            field["default"] = json!("V3");
        }
    }
    let definition = parse(&definition.to_string()).unwrap();
    assert_eq!(class_in(&definition, &Map::new(), KPI_CLASS), InformationClass::V3);
    assert_eq!(class_in(&definition, &Map::new(), DATA_CLASS), InformationClass::V3);
    assert_eq!(class_in(&definition, &Map::new(), CODE_CLASS), InformationClass::V2);
}

#[test]
fn a_change_from_or_to_v3_needs_a_second_person() {
    let definition = bundled().unwrap();
    let before = classes("V2", json!({}));
    let changed = |key: &str, class: &str| {
        let mut after = before.clone();
        after.insert(key.to_owned(), json!(class));
        class_changes(&definition, &before, &after)
    };
    assert_eq!(class_changes(&definition, &before, &before), []);
    let to_v1 = changed(CODE_CLASS, "V1");
    assert_eq!(
        to_v1,
        [ClassChange {
            key: CODE_CLASS.to_owned(),
            label: "Vertraulichkeitsklasse des Softwarecodes".to_owned(),
            before: InformationClass::V2,
            after: InformationClass::V1
        }]
    );
    assert!(!needs_four_eyes(&to_v1));
    for key in CLASS_FIELDS {
        assert!(needs_four_eyes(&changed(key, "V3")), "{key} to V3");
    }
    let from_v3 = classes("V3", json!({}));
    let mut lowered = from_v3.clone();
    lowered.insert(DOCS_CLASS.to_owned(), json!("V2"));
    assert!(
        needs_four_eyes(&class_changes(&definition, &from_v3, &lowered)),
        "from V3"
    );
    let mut stored_before = map(json!({ DATA_CLASS: "V3" }));
    let derived_after = map(json!({ DATA_CLASS: "V3", KPI_CLASS: "V3" }));
    assert!(
        class_changes(&definition, &stored_before, &derived_after).is_empty(),
        "a derived class read the same"
    );
    stored_before.insert(KPI_CLASS.to_owned(), json!("V1"));
    assert!(needs_four_eyes(&class_changes(
        &definition,
        &stored_before,
        &derived_after
    )));
}
