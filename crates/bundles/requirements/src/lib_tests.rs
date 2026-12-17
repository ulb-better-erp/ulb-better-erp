use serde_json::json;

use super::*;

fn section(key: &str, text: &str) -> serde_json::Value {
    json!({ "key": key, "heading": "", "text": text })
}

fn problems(value: serde_json::Value) -> Vec<String> {
    check_content(&{ value }).expect_err("refused")
}

#[test]
fn keys_are_numbers_with_up_to_three_parts() {
    assert_eq!(key_parts("1"), Some(vec![1]));
    assert_eq!(key_parts("2.1"), Some(vec![2, 1]));
    assert_eq!(key_parts("2.1.3"), Some(vec![2, 1, 3]));
    assert_eq!(key_parts("999"), Some(vec![999]));
    for bad in [
        "", "0", "01", "1.", ".1", "1..2", "1.2.3.4", "1000", "a", "1a", "-1", "+1", " 1", "1.0",
    ] {
        assert_eq!(key_parts(bad), None, "{bad}");
    }
}

#[test]
fn keys_order_as_numbers() {
    assert_eq!(compare_keys("2", "10"), Ordering::Less);
    assert_eq!(compare_keys("2", "2.1"), Ordering::Less);
    assert_eq!(compare_keys("2.1", "3"), Ordering::Less);
    assert_eq!(compare_keys("2.10", "2.9"), Ordering::Greater);
    assert_eq!(compare_keys("4", "4"), Ordering::Equal);
}

#[test]
fn a_title_is_trimmed_and_limited() {
    assert_eq!(check_title("  Export  "), Ok("Export".to_owned()));
    assert_eq!(
        check_title(&"ä".repeat(MAX_TITLE_CHARS)).map(|t| t.chars().count()),
        Ok(MAX_TITLE_CHARS)
    );
    assert!(check_title(&"ä".repeat(MAX_TITLE_CHARS + 1)).is_err());
    assert!(check_title(" ").is_err());
    assert!(check_title("a\u{7}b").is_err());
}

// req: ANF-01.1
#[test]
fn a_version_is_numbered_sections_in_ascending_order() {
    let ok = check_content(&json!([
        { "key": "1", "heading": " Ziel ", "text": " Merkliste exportieren " },
        section("2", "Anforderungen"),
        section("2.1", "Export als RIS"),
        section("2.2", "Umlaute bleiben"),
        section("10", "Abnahme"),
    ]))
    .expect("valid");
    assert_eq!(ok[0].heading, "Ziel");
    assert_eq!(ok[0].text, "Merkliste exportieren");
    assert_eq!(ok.len(), 5);

    let found = problems(json!([section("2", "b"), section("1", "a"), section("1", "c")]));
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().any(|p| p.starts_with("sections.1.key: 1 steht nach 2")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|p| p.starts_with("sections.2.key: 1 kommt doppelt vor")),
        "{found:?}"
    );
    assert!(
        problems(json!([]))
            .iter()
            .any(|p| p.contains("mindestens einen Abschnitt"))
    );
    assert!(
        problems(json!([{ "key": "1" }]))
            .iter()
            .any(|p| p == "sections.0: Überschrift und Text fehlen.")
    );
    assert!(
        problems(json!([section("x", "a")]))
            .iter()
            .any(|p| p.starts_with("sections.0.key:"))
    );
}

#[test]
fn unknown_fields_are_refused_not_dropped() {
    for value in [
        json!([{ "key": "1", "text": "a", "colour": "red" }]),
        json!([{ "key": "1", "text": "a", "images": [{ "file_id": 1, "alt": "x", "url": "/x" }] }]),
        json!([{ "key": "1", "text": "a", "images": [{ "file_id": 1, "alt": "x",
            "markers": [{ "shape": "arrow", "from": { "x": 1, "y": 1 }, "to": { "x": 2, "y": 2 }, "svg": "<script>" }] }] }]),
        json!([{ "key": "1", "text": "a", "images": [{ "file_id": 1, "alt": "x",
            "markers": [{ "shape": "star", "from": { "x": 1, "y": 1 }, "to": { "x": 2, "y": 2 } }] }] }]),
        json!([{ "key": "1", "text": "a", "images": [{ "file_id": 1, "alt": "x",
            "markers": [{ "shape": "arrow", "from": { "x": 1, "y": 1, "z": 3 }, "to": { "x": 2, "y": 2 } }] }] }]),
        json!({ "key": "1" }),
    ] {
        let found = problems(value.clone());
        assert_eq!(found.len(), 1, "{value}: {found:?}");
        assert!(found[0].starts_with("sections: "), "{found:?}");
    }
}

#[test]
fn every_limit_of_a_section_is_checked() {
    let long = |n: usize| "a".repeat(n);
    let at_limit = json!([{ "key": "1", "heading": long(MAX_HEADING_CHARS), "text": long(MAX_TEXT_CHARS) }]);
    assert!(check_content(&at_limit).is_ok());
    let over =
        problems(json!([{ "key": "1", "heading": long(MAX_HEADING_CHARS + 1), "text": long(MAX_TEXT_CHARS + 1) }]));
    assert_eq!(over.len(), 2, "{over:?}");
    let control = problems(json!([{ "key": "1", "heading": "a\u{1b}b", "text": "x" }]));
    assert_eq!(control, ["sections.0.heading: enthält Steuerzeichen."]);
    let many: Vec<serde_json::Value> = (1..=MAX_SECTIONS + 1).map(|n| section(&n.to_string(), "x")).collect();
    assert!(problems(json!(many)).iter().any(|p| p.contains("Abschnitte")));
    let enough: Vec<serde_json::Value> = (1..=MAX_SECTIONS).map(|n| section(&n.to_string(), "x")).collect();
    assert!(check_content(&json!(enough)).is_ok());
}

fn marker(shape: &str, from: (u16, u16), to: (u16, u16), label: &str) -> serde_json::Value {
    json!({ "shape": shape, "from": { "x": from.0, "y": from.1 }, "to": { "x": to.0, "y": to.1 }, "label": label })
}

// req: ANF-07.1
#[test]
fn images_carry_arrows_circles_and_rectangles_as_vectors() {
    let sections = check_content(&json!([{ "key": "1", "text": "Fehler in der Trefferliste",
        "images": [{ "file_id": 7, "alt": "Trefferliste", "markers": [
            marker("arrow", (100, 100), (400, 300), "hier"),
            marker("circle", (500, 500), (1000, 1000), ""),
            marker("rect", (0, 0), (10, 10), "Alternative"),
        ] }] }]))
    .expect("valid");
    let image = &sections[0].images[0];
    assert_eq!(
        image.markers.iter().map(|m| m.shape).collect::<Vec<_>>(),
        [Shape::Arrow, Shape::Circle, Shape::Rect]
    );
    assert_eq!(serde_json::to_value(&image.markers[0]).expect("json")["shape"], "arrow");
    assert_eq!(files_of(&sections), [7]);
}

// req: ANF-07.1
#[test]
fn every_limit_of_an_image_and_its_markers_is_checked() {
    let image = |file: u64, alt: &str, markers: Vec<serde_json::Value>| json!([{ "key": "1", "text": "x", "images": [{ "file_id": file, "alt": alt, "markers": markers }] }]);
    assert_eq!(
        problems(image(0, "a", vec![])),
        ["sections.0.images.0.file_id: nennt keine Datei."]
    );
    assert_eq!(
        problems(image(1, " ", vec![])),
        ["sections.0.images.0.alt: Die Bildbeschreibung fehlt."]
    );
    assert_eq!(problems(image(1, &"a".repeat(MAX_LABEL_CHARS + 1), vec![])).len(), 1);
    assert!(check_content(&image(1, &"a".repeat(MAX_LABEL_CHARS), vec![])).is_ok());
}

fn one_image(markers: &[serde_json::Value]) -> serde_json::Value {
    json!([{ "key": "1", "text": "x", "images": [{ "file_id": 1, "alt": "a", "markers": markers }] }])
}

// req: ANF-07.1
#[test]
fn every_limit_of_a_marker_is_checked() {
    let image = |_: u64, _: &str, markers: Vec<serde_json::Value>| one_image(&markers);
    let outside = problems(image(1, "a", vec![marker("arrow", (1001, 0), (0, 1001), "")]));
    assert_eq!(
        outside,
        [
            "sections.0.images.0.markers.0.from: liegt außerhalb des Bildes (0 bis 1000).",
            "sections.0.images.0.markers.0.to: liegt außerhalb des Bildes (0 bis 1000).",
        ]
    );
    assert!(check_content(&image(1, "a", vec![marker("rect", (1000, 0), (0, 1000), "")])).is_ok());
    assert_eq!(
        problems(image(1, "a", vec![marker("circle", (5, 5), (5, 5), "")])),
        ["sections.0.images.0.markers.0: Anfang und Ende sind derselbe Punkt."]
    );
    assert_eq!(
        problems(image(
            1,
            "a",
            vec![marker("arrow", (5, 5), (5, 6), &"b".repeat(MAX_LABEL_CHARS + 1))]
        ))
        .len(),
        1
    );
    assert!(
        check_content(&image(
            1,
            "a",
            vec![marker("arrow", (5, 5), (5, 6), &"b".repeat(MAX_LABEL_CHARS))]
        ))
        .is_ok()
    );
    assert_eq!(
        problems(image(1, "a", vec![marker("arrow", (5, 5), (5, 6), "a\nb")])),
        ["sections.0.images.0.markers.0.label: enthält Steuerzeichen."]
    );
}

// req: ANF-07.1
#[test]
fn every_limit_of_the_images_of_a_section_is_checked() {
    let image = |_: u64, _: &str, markers: Vec<serde_json::Value>| one_image(&markers);
    let many = vec![marker("arrow", (1, 1), (2, 2), ""); MAX_MARKERS + 1];
    assert_eq!(problems(image(1, "a", many)).len(), 1);
    assert!(check_content(&image(1, "a", vec![marker("arrow", (1, 1), (2, 2), ""); MAX_MARKERS])).is_ok());
    let images: Vec<serde_json::Value> = (1..=MAX_IMAGES as u64 + 1)
        .map(|n| json!({ "file_id": n, "alt": "a" }))
        .collect();
    assert_eq!(
        problems(json!([{ "key": "1", "text": "x", "images": images }])).len(),
        1
    );
    let images: Vec<serde_json::Value> = (1..=MAX_IMAGES as u64)
        .map(|n| json!({ "file_id": n, "alt": "a" }))
        .collect();
    let ok = check_content(
        &json!([{ "key": "1", "text": "x", "images": images }, { "key": "2", "text": "y",
        "images": [{ "file_id": 3, "alt": "b" }] }]),
    )
    .expect("valid");
    assert_eq!(files_of(&ok), (1..=MAX_IMAGES as u64).collect::<Vec<_>>());
}

// req: ANF-01.1
#[test]
fn a_version_names_the_sections_it_added_changed_and_removed() {
    let read = |value: serde_json::Value| check_content(&value).expect("valid");
    let v1 = read(json!([
        section("1", "Ziel"),
        section("2.1", "RIS"),
        section("2.2", "Umlaute")
    ]));
    let v2 = read(json!([
        section("1", "Ziel"),
        section("2.1", "RIS und BibTeX"),
        section("2.3", "Sprungmarke")
    ]));
    let found = changes(&v1, &v2);
    assert_eq!(found.added, ["2.3"]);
    assert_eq!(found.changed, ["2.1"]);
    assert_eq!(found.removed, ["2.2"]);
    assert!(!found.is_empty());
    assert!(changes(&v1, &v1).is_empty());
    assert!(
        !Changes {
            added: vec!["1".into()],
            ..Changes::default()
        }
        .is_empty()
    );
    assert!(
        !Changes {
            removed: vec!["1".into()],
            ..Changes::default()
        }
        .is_empty()
    );
}

// req: ANF-01.2
#[test]
fn a_newer_version_waits_while_the_released_one_is_built() {
    assert_eq!(release_note(1, None), None);
    assert_eq!(release_note(2, Some(2)), None);
    assert_eq!(release_note(2, Some(3)), None);
    assert_eq!(
        release_note(3, Some(2)).as_deref(),
        Some("Umgesetzt wird Version 2. Version 3 wartet noch auf Freigabe.")
    );
}

#[test]
fn an_empty_text_may_arrive_as_null() {
    let read = check_content(&json!([{ "key": "1", "heading": null, "text": "x",
        "images": [{ "file_id": 1, "alt": "a", "markers": [
            { "shape": "rect", "from": { "x": 1, "y": 1 }, "to": { "x": 2, "y": 2 }, "label": null }] }] },
        { "key": "2", "heading": "h", "text": null }]))
    .expect("valid");
    assert_eq!(read[0].heading, "");
    assert_eq!(read[1].text, "");
    assert_eq!(read[0].images[0].markers[0].label, "");
    assert_eq!(
        problems(json!([{ "key": "1", "text": "x", "images": [{ "file_id": 1, "alt": null }] }])),
        ["sections.0.images.0.alt: Die Bildbeschreibung fehlt."]
    );
}

#[test]
fn an_intake_name_is_trimmed_and_limited() {
    assert_eq!(
        check_intake_name("  Anforderungen Katalog "),
        Ok("Anforderungen Katalog".to_owned())
    );
    assert_eq!(check_intake_name(" "), Err("Der Name fehlt.".to_owned()));
    let long = "a".repeat(MAX_INTAKE_NAME_CHARS + 1);
    assert!(check_intake_name(&long).is_err());
    assert!(check_intake_name(&"a".repeat(MAX_INTAKE_NAME_CHARS)).is_ok());
    assert_eq!(
        check_intake_name("a\u{7}b"),
        Err("Der Name enthält Steuerzeichen.".to_owned())
    );
}

#[test]
fn a_submission_carries_no_images() {
    let sections = check_content(&serde_json::json!([
        section("1", "Ziel"),
        { "key": "2", "text": "Bild", "images": [{ "file_id": 4, "alt": "Skizze" }] },
        { "key": "3", "text": "Bild", "images": [{ "file_id": 5, "alt": "Skizze" }] },
    ]))
    .expect("valid");
    assert_eq!(
        submission_problems(&sections),
        vec![
            "sections.1.images: Eine Einreichung trägt keine Bilder; das Team ergänzt sie.".to_owned(),
            "sections.2.images: Eine Einreichung trägt keine Bilder; das Team ergänzt sie.".to_owned(),
        ]
    );
    let plain = check_content(&serde_json::json!([section("1", "Ziel")])).expect("valid");
    assert_eq!(submission_problems(&plain), Vec::<String>::new());
}
