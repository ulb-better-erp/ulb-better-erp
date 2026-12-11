use std::fmt::Write as _;

use serde_json::{Value, json};

use super::{MAX_BYTES, MAX_DEPTH, MAX_DOCUMENTS, MAX_NODES, YamlError, dump, load};
use crate::tests::{Rng, tricky_texts};

#[test]
fn plain_scalars_read_as_yaml_1_2_core_and_quoted_ones_stay_text() {
    let cases = [
        ("a: true", json!({ "a": true })),
        ("a: False", json!({ "a": false })),
        ("a: yes", json!({ "a": "yes" })),
        ("a: no", json!({ "a": "no" })),
        ("a: ~", json!({ "a": null })),
        ("a:", json!({ "a": null })),
        ("a: 12", json!({ "a": 12 })),
        ("a: -3", json!({ "a": -3 })),
        ("a: 0x10", json!({ "a": 16 })),
        ("a: 1.5", json!({ "a": 1.5 })),
        ("a: .inf", json!({ "a": ".inf" })),
        ("a: '12'", json!({ "a": "12" })),
        ("a: \"true\"", json!({ "a": "true" })),
        ("a: |\n  x\n  y\n", json!({ "a": "x\ny\n" })),
        ("a: >-\n  x\n  y\n", json!({ "a": "x y" })),
        ("1: x", json!({ "1": "x" })),
    ];
    for (text, expected) in cases {
        assert_eq!(load(text), Ok(vec![expected]), "{text}");
    }
}

#[test]
fn aliases_count_every_node_they_stand_for() {
    // "Billion laughs": nine levels of ten aliases each.
    let mut text = String::from("a: &a [x, x, x, x, x, x, x, x, x, x]\n");
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i"];
    for pair in names.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let list = vec![format!("*{from}"); 10].join(", ");
        let _ = writeln!(text, "{to}: &{to} [{list}]");
    }
    assert_eq!(load(&text), Err(YamlError::TooManyNodes));
    // A few aliases are fine and expand to copies.
    assert_eq!(
        load("a: &x [1, 2]\nb: *x\n"),
        Ok(vec![json!({ "a": [1, 2], "b": [1, 2] })])
    );
}

#[test]
fn every_limit_refuses_with_its_own_error() {
    assert_eq!(load(&"#".repeat(MAX_BYTES + 1)), Err(YamlError::TooLarge));
    let deep = format!("{}1{}", "[".repeat(MAX_DEPTH + 1), "]".repeat(MAX_DEPTH + 1));
    assert_eq!(load(&deep), Err(YamlError::TooDeep));
    let just_deep_enough = format!("{}1{}", "[".repeat(MAX_DEPTH), "]".repeat(MAX_DEPTH));
    assert!(load(&just_deep_enough).is_ok());
    let many = "a: 1\n---\n".repeat(MAX_DOCUMENTS + 1);
    assert_eq!(load(&many), Err(YamlError::TooManyDocuments));
    assert_eq!(
        load(&"a: 1\n---\n".repeat(MAX_DOCUMENTS)).map(|docs| docs.len()),
        Ok(MAX_DOCUMENTS)
    );
}

#[test]
fn a_syntax_error_names_line_and_column() {
    match load("a: 1\nb: [1, 2\nc: 3\n") {
        Err(YamlError::Syntax { line, .. }) => assert!(line >= 2, "line {line}"),
        other => panic!("expected a syntax error, got {other:?}"),
    }
}

#[test]
fn empty_documents_are_left_out() {
    assert_eq!(load("---\n---\na: 1\n---\n"), Ok(vec![json!({ "a": 1 })]));
    assert_eq!(load(""), Ok(vec![]));
}

#[test]
fn tricky_texts_survive_a_dump_as_keys_and_values() {
    for &text in tricky_texts() {
        let mut map = serde_json::Map::new();
        map.insert(text.to_owned(), json!(text));
        map.insert("zz-list".to_owned(), json!([text, { text: text }, [text]]));
        let value = Value::Object(map);
        let written = dump(std::slice::from_ref(&value));
        assert_eq!(
            load(&written),
            Ok(vec![value.clone()]),
            "text {text:?} written as:\n{written}"
        );
    }
}

#[test]
fn multi_line_text_is_written_as_a_literal_block_when_that_is_exact() {
    let written = dump(&[json!({ "description": "Zeile eins\nZeile zwei\n" })]);
    assert_eq!(written, "description: |\n  Zeile eins\n  Zeile zwei\n");
    let written = dump(&[json!({ "description": "eins\n\nzwei" })]);
    assert_eq!(written, "description: |-\n  eins\n\n  zwei\n");
    // Leading spaces cannot be a block without an indentation indicator.
    let written = dump(&[json!({ "description": " eins\nzwei" })]);
    assert_eq!(written, "description: \" eins\\nzwei\"\n");
}

#[test]
fn generated_values_survive_dump_and_load() {
    let mut rng = Rng::new(0x5eed_cafe);
    for round in 0..500 {
        let documents: Vec<Value> = (0..=rng.below(3)).map(|_| rng.map_value(3)).collect();
        let written = dump(&documents);
        let read = load(&written).unwrap_or_else(|error| panic!("round {round}: {error}\n{written}"));
        let expected: Vec<Value> = documents.into_iter().filter(|value| !value.is_null()).collect();
        assert_eq!(read, expected, "round {round}, written as:\n{written}");
    }
}

#[test]
fn a_syntax_error_has_the_exact_place() {
    assert_eq!(
        load("a: b: c\n"),
        Err(YamlError::Syntax {
            line: 1,
            column: 5,
            message: "mapping values are not allowed in this context".to_owned()
        })
    );
}

#[test]
fn every_limit_is_inclusive() {
    let mut exact = "#".repeat(MAX_BYTES - 2);
    exact.push_str("\na");
    assert_eq!(load(&exact).map(|docs| docs.len()), Ok(1));
    // A flow list is one node plus one per item.
    let items = |count: usize| format!("[{}]", vec!["1"; count].join(","));
    assert_eq!(load(&items(MAX_NODES - 1)).map(|docs| docs.len()), Ok(1));
    assert_eq!(load(&items(MAX_NODES)), Err(YamlError::TooManyNodes));
}

#[test]
fn empty_maps_and_lists_survive_in_every_place() {
    let value = json!({ "a": {}, "b": [], "c": [[], {}, [[]], [{}]], "d": { "e": [] }, "f": [{ "g": {} }] });
    let written = dump(std::slice::from_ref(&value));
    assert_eq!(load(&written), Ok(vec![value]), "written as:\n{written}");
}
