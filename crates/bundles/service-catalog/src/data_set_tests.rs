use serde_json::{Map, Value, json};

use crate::data_set::{Definition, FieldType, MAX_ENTRIES, bundled, check, is_empty, missing, parse, with_defaults};
use crate::phase::LAST_POINT;

fn table() -> Definition {
    bundled().unwrap()
}

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

/// A value that fills `key` and that the check accepts.
fn filled(definition: &Definition, key: &str) -> Value {
    match &definition.field(key).unwrap().kind {
        FieldType::Text { .. } | FieldType::LongText { .. } => json!("Ein Wert"),
        FieldType::ClosedList {
            options,
            multiple: true,
        } => json!([options[0]]),
        FieldType::ClosedList {
            options,
            multiple: false,
        } => json!(options[0]),
        FieldType::OpenList => json!(["Eintrag"]),
        FieldType::Auto => unreachable!("{key} is set by the platform"),
    }
}

/// Every field a person can fill, filled.
fn complete(definition: &Definition) -> Map<String, Value> {
    definition
        .fields
        .iter()
        .filter(|field| field.kind != FieldType::Auto)
        .map(|field| (field.key.clone(), filled(definition, &field.key)))
        .collect()
}

const LABELS: [&str; 29] = [
    "id",
    "visibilityLevel",
    "name",
    "shortDescription",
    "mediumDescription",
    "longDescription",
    "references",
    "webInfo",
    "realizationStatus",
    "families",
    "groups",
    "keywords",
    "features",
    "variants",
    "targetGroups",
    "requesters",
    "provider",
    "maintainer",
    "deploymentTime",
    "accessPoint",
    "operatingHours",
    "supportHours",
    "contactOrganizations",
    "contactPeople",
    "quality",
    "serviceLevel",
    "price",
    "requirements",
    "regulations",
];

// req: SVC-02.1
#[test]
fn the_api_uses_the_labels_of_the_core_data_set() {
    let definition = table();
    assert_eq!(
        (definition.name.as_str(), definition.version.as_str()),
        ("Kerndatensatz Service", "2.4")
    );
    assert_eq!(definition.keys(), LABELS);
    let elements: Vec<&str> = definition.fields.iter().map(|field| field.element.as_str()).collect();
    assert_eq!(elements[..4], ["1.1", "1.2", "1.3", "1.4"]);
}

#[test]
fn the_target_groups_are_the_closed_list_of_the_data_set() {
    let options = [
        "Studierende",
        "(Alle) Mitarbeitende",
        "Lehrende",
        "Forschende",
        "Gäste",
        "Einrichtungen",
        "Univerwaltung",
    ];
    let expected = FieldType::ClosedList {
        options: options.map(str::to_owned).to_vec(),
        multiple: true,
    };
    assert_eq!(table().field("targetGroups").unwrap().kind, expected);
}

// req: SVC-08.1
#[test]
fn the_core_data_set_is_kept_in_german_only() {
    let raw: Value = serde_json::from_str(crate::data_set::DEFINITION).unwrap();
    let allowed = [
        "element",
        "section",
        "key",
        "label",
        "type",
        "help",
        "mandatory_from",
        "default",
        "internal",
        "options",
        "multiple",
        "max_length",
    ];
    for field in raw["fields"].as_array().unwrap() {
        for key in field.as_object().unwrap().keys() {
            assert!(
                allowed.contains(&key.as_str()),
                "{key}: one German label and help text, no second language"
            );
        }
    }
    for field in table().fields {
        assert!(!field.label.is_empty() && !field.help.is_empty(), "{}", field.key);
    }
}

// req: SVC-02.2
#[test]
fn a_new_draft_needs_only_name_and_short_description() {
    let definition = table();
    let at_creation: Vec<&str> = definition
        .fields
        .iter()
        .filter(|field| field.mandatory_at(0))
        .map(|field| field.key.as_str())
        .collect();
    assert_eq!(at_creation, ["visibilityLevel", "name", "shortDescription"]);
    let draft = with_defaults(
        &definition,
        &object(&json!({ "name": "Fernleihe", "shortDescription": "Bücher aus anderen Bibliotheken." })),
    );
    assert_eq!(draft["visibilityLevel"], json!("privat"), "visibility has a default");
    assert_eq!(draft["provider"], json!("ULB"));
    assert_eq!(missing(&definition, &draft, 0).len(), 0);
    let keys: Vec<&str> = missing(&definition, &Map::new(), 0)
        .iter()
        .map(|field| field.key.as_str())
        .collect();
    assert_eq!(keys, ["visibilityLevel", "name", "shortDescription"]);
}

// req: SVC-01.2
#[test]
fn a_draft_lacking_any_field_mandatory_at_a_decision_point_names_that_field() {
    let definition = table();
    let full = complete(&definition);
    for point in 0..=LAST_POINT {
        assert!(
            missing(&definition, &full, point).is_empty(),
            "a complete draft passes point {point}"
        );
        for field in definition.fields.iter().filter(|field| field.mandatory_at(point)) {
            for empty in [Value::Null, json!(""), json!("  "), json!([])] {
                let mut values = full.clone();
                values.insert(field.key.clone(), empty.clone());
                let named: Vec<&str> = missing(&definition, &values, point)
                    .iter()
                    .map(|field| field.key.as_str())
                    .collect();
                assert_eq!(named, [field.key.as_str()], "point {point}, {} = {empty}", field.key);
                values.remove(&field.key);
                assert_eq!(missing(&definition, &values, point).len(), 1);
            }
        }
    }
    let at_last = definition
        .fields
        .iter()
        .filter(|field| field.mandatory_at(LAST_POINT))
        .count();
    let fillable = definition
        .fields
        .iter()
        .filter(|field| field.kind != FieldType::Auto)
        .count();
    assert!(
        at_last + 3 >= fillable,
        "the data set is nearly complete by the last point: {at_last} of {fillable}"
    );
    for point in 1..=LAST_POINT {
        assert!(
            definition
                .fields
                .iter()
                .any(|field| field.mandatory_from == Some(point)),
            "point {point} asks for at least one field"
        );
    }
}

#[test]
fn the_check_keeps_valid_values_and_drops_empty_ones() {
    let definition = table();
    let input = object(&json!({
        "name": "  Fernleihe ",
        "longDescription": "Zeile eins\nZeile zwei",
        "targetGroups": ["Studierende", "Gäste"],
        "keywords": [" Fernleihe ", "Bestellung"],
        "visibilityLevel": "lokal",
        "references": "",
        "families": [],
        "price": null,
    }));
    let values = check(&definition, &input).unwrap();
    assert_eq!(
        Value::Object(values),
        json!({
            "visibilityLevel": "lokal",
            "name": "Fernleihe",
            "longDescription": "Zeile eins\nZeile zwei",
            "keywords": ["Fernleihe", "Bestellung"],
            "targetGroups": ["Studierende", "Gäste"],
        })
    );
}

fn refused_inputs() -> Vec<(Value, &'static str, &'static str)> {
    vec![
        (json!({ "colour": "rot" }), "colour", "is no field of the core data set"),
        (json!({ "id": "SV-1" }), "id", "is set by the platform"),
        (
            json!({ "realizationStatus": "Aktiv" }),
            "realizationStatus",
            "is set by the platform",
        ),
        (json!({ "name": 3 }), "name", "must be text"),
        (
            json!({ "name": "x".repeat(121) }),
            "name",
            "is longer than 120 characters",
        ),
        (json!({ "name": "a\nb" }), "name", "holds a control character"),
        (
            json!({ "longDescription": "a\u{7}b" }),
            "longDescription",
            "holds a control character",
        ),
        (
            json!({ "visibilityLevel": "geheim" }),
            "visibilityLevel",
            "\"geheim\" is no option",
        ),
        (
            json!({ "visibilityLevel": ["lokal"] }),
            "visibilityLevel",
            "must be one option",
        ),
    ]
}

fn refused_lists() -> Vec<(Value, &'static str, &'static str)> {
    let many: Vec<String> = (0..=MAX_ENTRIES).map(|index| format!("w{index}")).collect();
    vec![
        (json!({ "targetGroups": "Gäste" }), "targetGroups", "must be a list"),
        (
            json!({ "targetGroups": ["Alle"] }),
            "targetGroups",
            "\"Alle\" is no option",
        ),
        (
            json!({ "targetGroups": ["Gäste", "Gäste"] }),
            "targetGroups",
            "\"Gäste\" is listed twice",
        ),
        (json!({ "keywords": [1] }), "keywords", "must be a list of texts"),
        (
            json!({ "keywords": [" "] }),
            "keywords",
            "entries are 1 to 100 characters of one line",
        ),
        (
            json!({ "keywords": ["x".repeat(101)] }),
            "keywords",
            "entries are 1 to 100 characters of one line",
        ),
        (json!({ "keywords": many }), "keywords", "has more than 30 entries"),
    ]
}

#[test]
fn the_check_names_every_refused_field() {
    let definition = table();
    for (input, field, message) in refused_inputs().into_iter().chain(refused_lists()) {
        let refusals = check(&definition, &object(&input)).unwrap_err();
        assert_eq!(refusals.len(), 1, "{input}");
        assert_eq!(
            (refusals[0].field.as_str(), refusals[0].message.as_str()),
            (field, message),
            "{input}"
        );
    }
    let both = check(&definition, &object(&json!({ "colour": 1, "name": 2 }))).unwrap_err();
    assert_eq!(both.len(), 2);
}

#[test]
fn values_at_their_limits_pass() {
    let definition = table();
    let most: Vec<String> = (0..MAX_ENTRIES).map(|index| format!("w{index}")).collect();
    let input = object(&json!({ "name": "ä".repeat(120), "keywords": most, "features": "a\tb" }));
    assert_eq!(check(&definition, &input).unwrap().len(), 3);
}

#[test]
fn emptiness_is_judged_by_content() {
    assert!(is_empty(&Value::Null));
    assert!(is_empty(&json!(" ")));
    assert!(is_empty(&json!([])));
    assert!(!is_empty(&json!("a")));
    assert!(!is_empty(&json!(["a"])));
    assert!(!is_empty(&json!(0)));
}

fn one(field: &Value) -> String {
    json!({ "name": "t", "version": "1", "fields": [field] }).to_string()
}

fn base() -> Value {
    json!({ "element": "1", "section": "S", "key": "name", "label": "Name", "type": "text", "help": "h" })
}

fn with(key: &str, value: Value) -> String {
    let mut field = base();
    field[key] = value;
    one(&field)
}

#[test]
fn broken_fields_are_refused() {
    assert!(parse(&one(&base())).is_ok());
    let long = "a".repeat(41);
    let cases = [
        (with("key", json!("Name")), "\"Name\" is no API label".to_owned()),
        (with("key", json!("na-me")), "\"na-me\" is no API label".to_owned()),
        (with("key", json!("")), "\"\" is no API label".to_owned()),
        (with("key", json!(long)), format!("{long:?} is no API label")),
        (
            with("label", json!(" ")),
            "name: label, section and help text are needed".to_owned(),
        ),
        (
            with("section", json!("")),
            "name: label, section and help text are needed".to_owned(),
        ),
        (
            with("help", json!("")),
            "name: label, section and help text are needed".to_owned(),
        ),
        (
            with("mandatory_from", json!(5)),
            "name: decision points run from 0 to 4".to_owned(),
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(parse(&text), Err(expected), "{text}");
    }
    assert!(parse(&with("mandatory_from", json!(4))).is_ok());
    assert!(parse("[]").is_err());
}

#[test]
fn a_field_twice_or_a_bad_default_is_refused() {
    let twice = json!({ "name": "t", "version": "1", "fields": [base(), base()] }).to_string();
    assert_eq!(parse(&twice), Err("name: listed twice".to_owned()));
    let mut field = base();
    field["max_length"] = json!(2);
    field["default"] = json!("abc");
    assert_eq!(
        parse(&one(&field)),
        Err("name: default is longer than 2 characters".to_owned())
    );
    field["default"] = json!("ab");
    assert!(parse(&one(&field)).is_ok());
}

#[test]
fn a_closed_list_needs_distinct_options() {
    let list = |options: Value| {
        let mut field = base();
        field["type"] = json!("closed_list");
        field["options"] = options;
        one(&field)
    };
    assert_eq!(
        parse(&list(json!([]))),
        Err("name: a closed list needs distinct options".to_owned())
    );
    assert_eq!(
        parse(&list(json!(["a", "a"]))),
        Err("name: a closed list needs distinct options".to_owned())
    );
    assert!(parse(&list(json!(["a", "b"]))).is_ok());
}

#[test]
fn a_field_the_platform_sets_has_no_default_and_is_never_mandatory() {
    let auto = |extra: Option<(&str, Value)>| {
        let mut field = base();
        field["type"] = json!("auto");
        if let Some((key, value)) = extra {
            field[key] = value;
        }
        one(&field)
    };
    assert!(parse(&auto(None)).is_ok());
    for extra in [("mandatory_from", json!(0)), ("default", json!("x"))] {
        assert_eq!(
            parse(&auto(Some(extra))),
            Err("name: the platform sets it, so it has no default and is never mandatory".to_owned())
        );
    }
}

#[test]
fn every_default_of_the_bundled_table_passes_its_own_check() {
    let definition = table();
    let defaults = with_defaults(&definition, &Map::new());
    assert_eq!(defaults.len(), 2);
    assert_eq!(check(&definition, &defaults).unwrap(), defaults);
}

/// The table of mandatory fields on the bundle's OKF page says what the field
/// table does: the page cannot drift from the data.
#[test]
fn the_okf_page_names_the_mandatory_fields_of_the_table() {
    let page = include_str!("../../../../okf/architecture/service-catalog.md");
    let rows: Vec<&str> = page
        .lines()
        .skip_while(|line| !line.starts_with("| Point | New fields |"))
        .skip(2)
        .take_while(|line| line.starts_with('|'))
        .collect();
    let definition = table();
    assert_eq!(rows.len(), usize::from(LAST_POINT) + 1);
    for (point, row) in rows.iter().enumerate() {
        let cells: Vec<&str> = row.trim_matches('|').split('|').map(str::trim).collect();
        let named: Vec<&str> = cells[1].split(", ").collect();
        let expected: Vec<&str> = definition
            .fields
            .iter()
            .filter(|field| field.mandatory_from.map(usize::from) == Some(point))
            .map(|field| field.key.as_str())
            .collect();
        assert_eq!(named, expected, "decision point {point}");
    }
}
