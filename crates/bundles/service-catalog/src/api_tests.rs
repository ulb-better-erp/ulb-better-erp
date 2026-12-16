use serde_json::{Map, Value, json};

use crate::api::{Reader, Visibility, may_read, record};
use crate::data_set::bundled;
use crate::phase::{Phase, Retirement};

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().unwrap().clone()
}

// req: SVC-10.1
#[test]
fn only_the_library_reads_the_catalog_and_integrations_only_public_entries() {
    use Reader::{Institution, Integration, Member, Outsider};
    use Visibility::{Local, Private, Public};
    let table = [
        (Private, Institution, true),
        (Private, Member, false),
        (Private, Integration, false),
        (Local, Institution, true),
        (Local, Member, true),
        (Local, Integration, false),
        (Public, Institution, true),
        (Public, Member, true),
        (Public, Integration, true),
        (Private, Outsider, false),
        (Local, Outsider, false),
        (Public, Outsider, false),
    ];
    for (visibility, reader, expected) in table {
        assert_eq!(may_read(visibility, reader), expected, "{visibility:?} {reader:?}");
    }
}

#[test]
fn visibility_is_read_from_the_data_set_and_defaults_to_private() {
    assert_eq!(
        Visibility::of(&object(&json!({ "visibilityLevel": "lokal" }))),
        Visibility::Local
    );
    assert_eq!(
        Visibility::of(&object(&json!({ "visibilityLevel": "öffentlich" }))),
        Visibility::Public
    );
    assert_eq!(
        Visibility::of(&object(&json!({ "visibilityLevel": "privat" }))),
        Visibility::Private
    );
    assert_eq!(
        Visibility::of(&object(&json!({ "visibilityLevel": "x" }))),
        Visibility::Private
    );
    assert_eq!(Visibility::of(&Map::new()), Visibility::Private);
    for visibility in [Visibility::Private, Visibility::Local, Visibility::Public] {
        assert_eq!(
            Visibility::of(&object(&json!({ "visibilityLevel": visibility.word() }))),
            visibility
        );
    }
}

fn sample() -> Map<String, Value> {
    object(&json!({ "name": "Fernleihe", "maintainer": ["Team 1.1.1"], "keywords": [], "price": " " }))
}

// req: SVC-02.3
#[test]
fn the_record_holds_every_label_with_id_and_status_from_the_platform() {
    let definition = bundled().unwrap();
    let member = record(&definition, "SV-7", &sample(), Phase::Operate, None, Reader::Member).unwrap();
    assert_eq!(member.keys().map(String::as_str).collect::<Vec<_>>(), definition.keys());
    assert_eq!(member["id"], json!("SV-7"));
    assert_eq!(member["realizationStatus"], json!("Aktiv"));
    assert_eq!(member["name"], json!("Fernleihe"));
    assert_eq!(member["maintainer"], json!(["Team 1.1.1"]));
    assert_eq!(
        (member["keywords"].clone(), member["price"].clone()),
        (Value::Null, Value::Null)
    );
}

#[test]
fn internal_information_never_leaves_the_platform() {
    let definition = bundled().unwrap();
    let outside = record(&definition, "SV-7", &sample(), Phase::Idea, None, Reader::Integration).unwrap();
    assert!(!outside.contains_key("maintainer"));
    assert_eq!(outside.len(), definition.fields.len() - 1);
    assert_eq!(outside["realizationStatus"], json!("In Vorbereitung"));
}

#[test]
fn the_record_shows_the_end_of_a_service() {
    let definition = bundled().unwrap();
    let ending = record(
        &definition,
        "SV-7",
        &sample(),
        Phase::Operate,
        Some(Retirement::Retired),
        Reader::Institution,
    )
    .unwrap();
    assert_eq!(ending["realizationStatus"], json!("Außer Betrieb"));
    assert!(
        record(
            &definition,
            "SV-7",
            &sample(),
            Phase::Design,
            Some(Retirement::Announced),
            Reader::Institution
        )
        .is_err()
    );
}
