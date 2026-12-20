//! Unit tests of the input check (#882): every enforced keyword with the
//! value just inside its boundary (no error) and just outside (an error for
//! exactly that field), so each comparison and branch is pinned.

use serde_json::{Map, Value, json};

use super::*;

/// A top-level object schema with one property `x`.
fn one(property: &Value) -> Value {
    json!({ "type": "object", "properties": { "x": property } })
}

fn object(input: &Value) -> Map<String, Value> {
    input.as_object().cloned().unwrap_or_default()
}

/// The fields with an error, sorted and without repeats.
fn fields(schema: &Value, input: &Value) -> Vec<String> {
    let mut fields: Vec<String> = input_errors(schema, &object(input))
        .into_iter()
        .map(|error| error.field)
        .collect();
    fields.sort();
    fields.dedup();
    fields
}

/// The fields with an error when `x` (declared as `property`) is `value`.
fn x_fields(property: &Value, value: &Value) -> Vec<String> {
    fields(&one(property), &json!({ "x": value }))
}

fn accepted(property: &Value, value: &Value) {
    assert_eq!(x_fields(property, value), Vec::<String>::new(), "{property} {value}");
}

fn refused(property: &Value, value: &Value) {
    assert_eq!(x_fields(property, value), vec!["x".to_owned()], "{property} {value}");
}

// --- type ---------------------------------------------------------------

#[test]
fn a_string_is_a_string() {
    accepted(&json!({ "type": "string" }), &json!("a"));
}

#[test]
fn a_number_is_not_a_string_when_negative() {
    refused(&json!({ "type": "string" }), &json!(-1));
}

#[test]
fn a_boolean_is_not_a_string() {
    refused(&json!({ "type": "string" }), &json!(true));
}

#[test]
fn null_is_left_to_the_command() {
    // REST turns blank text into null; the command names an empty field in
    // its own words, alike on both doors.
    accepted(
        &json!({ "type": "string", "minLength": 1, "pattern": "^a$" }),
        &Value::Null,
    );
}

#[test]
fn null_of_a_required_field_is_left_to_the_command() {
    let schema = json!({ "type": "object", "properties": { "a": { "type": "integer" } }, "required": ["a"] });
    assert_eq!(fields(&schema, &json!({ "a": null })), Vec::<String>::new());
}

#[test]
fn blank_text_is_left_to_the_command() {
    accepted(
        &json!({ "type": "string", "minLength": 2, "pattern": "^a$" }),
        &json!(" \n "),
    );
}

#[test]
fn blank_text_still_has_to_be_of_an_allowed_type() {
    refused(&json!({ "type": "integer" }), &json!(" "));
}

#[test]
fn text_around_blanks_is_checked() {
    refused(&json!({ "type": "string", "maxLength": 2 }), &json!(" a "));
}

#[test]
fn a_whole_number_is_an_integer() {
    accepted(&json!({ "type": "integer" }), &json!(3));
}

#[test]
fn a_negative_whole_number_is_an_integer() {
    accepted(&json!({ "type": "integer" }), &json!(-3));
}

#[test]
fn a_fraction_is_not_an_integer() {
    refused(&json!({ "type": "integer" }), &json!(1.5));
}

#[test]
fn a_string_of_digits_is_not_an_integer() {
    refused(&json!({ "type": "integer" }), &json!("3"));
}

#[test]
fn a_fraction_is_a_number() {
    accepted(&json!({ "type": "number" }), &json!(1.5));
}

#[test]
fn an_integer_is_a_number() {
    accepted(&json!({ "type": "number" }), &json!(3));
}

#[test]
fn a_string_is_not_a_number() {
    refused(&json!({ "type": "number" }), &json!("1.5"));
}

#[test]
fn a_boolean_is_a_boolean() {
    accepted(&json!({ "type": "boolean" }), &json!(false));
}

#[test]
fn a_word_is_not_a_boolean() {
    refused(&json!({ "type": "boolean" }), &json!("true"));
}

#[test]
fn one_is_not_a_boolean() {
    refused(&json!({ "type": "boolean" }), &json!(1));
}

#[test]
fn an_object_is_an_object() {
    accepted(&json!({ "type": "object" }), &json!({ "a": 1 }));
}

#[test]
fn a_list_is_not_an_object() {
    refused(&json!({ "type": "object" }), &json!([]));
}

#[test]
fn a_list_is_a_list() {
    accepted(&json!({ "type": "array" }), &json!([1]));
}

#[test]
fn an_object_is_not_a_list() {
    refused(&json!({ "type": "array" }), &json!({}));
}

#[test]
fn null_is_null() {
    accepted(&json!({ "type": "null" }), &Value::Null);
}

#[test]
fn zero_is_not_null() {
    refused(&json!({ "type": "null" }), &json!(0));
}

#[test]
fn a_type_list_admits_each_of_its_types() {
    let property = json!({ "type": ["string", "null"] });
    accepted(&property, &json!("a"));
    accepted(&property, &Value::Null);
}

#[test]
fn a_type_list_refuses_a_type_outside_it() {
    refused(&json!({ "type": ["string", "null"] }), &json!(true));
}

#[test]
fn a_type_list_applies_string_rules_to_a_string() {
    refused(&json!({ "type": ["string", "null"], "minLength": 2 }), &json!("a"));
}

#[test]
fn a_type_list_applies_no_string_rule_to_null() {
    accepted(&json!({ "type": ["string", "null"], "minLength": 2 }), &Value::Null);
}

#[test]
fn a_property_without_type_takes_any_value() {
    accepted(&json!({ "description": "anything" }), &json!([1, "a"]));
}

// --- digits from a URL --------------------------------------------------

#[test]
fn digits_from_a_url_count_as_text_where_only_a_string_is_allowed() {
    accepted(&json!({ "type": "string" }), &json!(42));
}

#[test]
fn digits_from_a_url_meet_a_pattern_as_their_text() {
    accepted(&json!({ "type": "string", "pattern": "^[0-9]{4}$" }), &json!(2026));
}

#[test]
fn digits_from_a_url_break_a_pattern_as_their_text() {
    refused(&json!({ "type": "string", "pattern": "^[0-9]{4}$" }), &json!(12));
}

#[test]
fn digits_from_a_url_break_a_minimum_length_as_their_text() {
    refused(&json!({ "type": "string", "minLength": 3 }), &json!(42));
}

#[test]
fn digits_from_a_url_break_a_maximum_length_as_their_text() {
    refused(&json!({ "type": "string", "maxLength": 3 }), &json!(1234));
}

#[test]
fn digits_from_a_url_meet_a_maximum_length_as_their_text() {
    accepted(&json!({ "type": "string", "maxLength": 3 }), &json!(123));
}

#[test]
fn digits_from_a_url_count_as_text_in_a_type_list() {
    accepted(&json!({ "type": ["string", "null"] }), &json!(7));
}

#[test]
fn a_fraction_is_never_text() {
    refused(&json!({ "type": "string" }), &json!(1.5));
}

#[test]
fn a_number_where_an_integer_is_allowed_is_no_text() {
    // `string` and `integer`: the number is an integer, string rules do not
    // apply to it.
    accepted(&json!({ "type": ["string", "integer"], "minLength": 5 }), &json!(42));
}

// --- enum, const --------------------------------------------------------

#[test]
fn a_value_of_the_enum_is_accepted() {
    accepted(&json!({ "type": "string", "enum": ["open", "done"] }), &json!("done"));
}

#[test]
fn a_value_outside_the_enum_is_refused() {
    refused(&json!({ "type": "string", "enum": ["open", "done"] }), &json!("closed"));
}

#[test]
fn an_enum_compares_numbers_by_value() {
    let property = json!({ "type": "integer", "enum": [1, 2] });
    accepted(&property, &json!(2));
    refused(&property, &json!(3));
}

#[test]
fn the_const_value_is_accepted() {
    accepted(&json!({ "const": "yes" }), &json!("yes"));
}

#[test]
fn another_value_than_the_const_is_refused() {
    refused(&json!({ "const": "yes" }), &json!("no"));
}

// --- pattern ------------------------------------------------------------

#[test]
fn a_pattern_is_searched_not_anchored() {
    accepted(&json!({ "type": "string", "pattern": "[0-9]" }), &json!("ab1cd"));
}

#[test]
fn a_string_without_the_pattern_is_refused() {
    refused(&json!({ "type": "string", "pattern": "[0-9]" }), &json!("abcd"));
}

#[test]
fn an_anchored_pattern_needs_the_whole_string() {
    refused(&json!({ "type": "string", "pattern": "^[a-z]+$" }), &json!("abc1"));
}

#[test]
fn the_secret_name_of_issue_882_is_refused() {
    refused(
        &json!({ "type": "string", "pattern": "^[a-z][a-z0-9_]{0,62}$" }),
        &json!("Bad Name!"),
    );
}

#[test]
fn a_good_secret_name_is_accepted() {
    accepted(
        &json!({ "type": "string", "pattern": "^[a-z][a-z0-9_]{0,62}$" }),
        &json!("bad_name"),
    );
}

// --- string length ------------------------------------------------------

#[test]
fn the_minimum_length_itself_is_accepted() {
    accepted(&json!({ "type": "string", "minLength": 2 }), &json!("ab"));
}

#[test]
fn one_character_below_the_minimum_length_is_refused() {
    refused(&json!({ "type": "string", "minLength": 2 }), &json!("a"));
}

#[test]
fn the_maximum_length_itself_is_accepted() {
    accepted(&json!({ "type": "string", "maxLength": 3 }), &json!("abc"));
}

#[test]
fn one_character_above_the_maximum_length_is_refused() {
    refused(&json!({ "type": "string", "maxLength": 3 }), &json!("abcd"));
}

#[test]
fn the_maximum_length_counts_characters_not_bytes() {
    // Six bytes in UTF-8, three characters.
    accepted(&json!({ "type": "string", "maxLength": 3 }), &json!("äöü"));
}

#[test]
fn the_minimum_length_counts_characters_not_bytes() {
    refused(&json!({ "type": "string", "minLength": 4 }), &json!("äöü"));
}

#[test]
fn an_empty_string_is_left_to_the_command() {
    accepted(&json!({ "type": "string", "minLength": 1 }), &json!(""));
}

#[test]
fn one_character_meets_a_minimum_length_of_one() {
    accepted(&json!({ "type": "string", "minLength": 1 }), &json!("a"));
}

// --- numbers ------------------------------------------------------------

#[test]
fn the_minimum_itself_is_accepted() {
    accepted(&json!({ "type": "integer", "minimum": 1 }), &json!(1));
}

#[test]
fn one_below_the_minimum_is_refused() {
    refused(&json!({ "type": "integer", "minimum": 1 }), &json!(0));
}

#[test]
fn a_fraction_below_the_minimum_is_refused() {
    refused(&json!({ "type": "number", "minimum": 1 }), &json!(0.5));
}

#[test]
fn the_maximum_itself_is_accepted() {
    accepted(&json!({ "type": "integer", "maximum": 10 }), &json!(10));
}

#[test]
fn one_above_the_maximum_is_refused() {
    refused(&json!({ "type": "integer", "maximum": 10 }), &json!(11));
}

#[test]
fn a_fraction_above_the_maximum_is_refused() {
    refused(&json!({ "type": "number", "maximum": 10 }), &json!(10.5));
}

#[test]
fn the_exclusive_minimum_itself_is_refused() {
    refused(&json!({ "type": "number", "exclusiveMinimum": 0 }), &json!(0));
}

#[test]
fn just_above_the_exclusive_minimum_is_accepted() {
    accepted(&json!({ "type": "number", "exclusiveMinimum": 0 }), &json!(0.001));
}

#[test]
fn below_the_exclusive_minimum_is_refused() {
    refused(&json!({ "type": "number", "exclusiveMinimum": 0 }), &json!(-1));
}

#[test]
fn the_exclusive_maximum_itself_is_refused() {
    refused(&json!({ "type": "number", "exclusiveMaximum": 10 }), &json!(10));
}

#[test]
fn just_below_the_exclusive_maximum_is_accepted() {
    accepted(&json!({ "type": "number", "exclusiveMaximum": 10 }), &json!(9.5));
}

#[test]
fn above_the_exclusive_maximum_is_refused() {
    refused(&json!({ "type": "number", "exclusiveMaximum": 10 }), &json!(11));
}

#[test]
fn a_negative_minimum_is_compared_as_a_number() {
    let property = json!({ "type": "integer", "minimum": -5 });
    accepted(&property, &json!(-5));
    refused(&property, &json!(-6));
}

#[test]
fn a_large_integer_is_compared_exactly() {
    // Above 2^53 a float comparison cannot tell these apart.
    let property = json!({ "type": "integer", "maximum": 9_007_199_254_740_993_u64 });
    accepted(&property, &json!(9_007_199_254_740_993_u64));
    refused(&property, &json!(9_007_199_254_740_994_u64));
}

// --- arrays -------------------------------------------------------------

#[test]
fn the_minimum_item_count_itself_is_accepted() {
    accepted(&json!({ "type": "array", "minItems": 1 }), &json!([1]));
}

#[test]
fn one_item_below_the_minimum_count_is_refused() {
    refused(&json!({ "type": "array", "minItems": 1 }), &json!([]));
}

#[test]
fn the_maximum_item_count_itself_is_accepted() {
    accepted(&json!({ "type": "array", "maxItems": 2 }), &json!([1, 2]));
}

#[test]
fn one_item_above_the_maximum_count_is_refused() {
    refused(&json!({ "type": "array", "maxItems": 2 }), &json!([1, 2, 3]));
}

#[test]
fn distinct_items_are_unique() {
    accepted(
        &json!({ "type": "array", "uniqueItems": true, "maxItems": 9 }),
        &json!([1, 2]),
    );
}

#[test]
fn a_repeated_item_is_refused_when_items_must_be_unique() {
    refused(
        &json!({ "type": "array", "uniqueItems": true, "maxItems": 9 }),
        &json!([1, 2, 1]),
    );
}

#[test]
fn a_repeated_item_is_accepted_when_uniqueness_is_off() {
    accepted(
        &json!({ "type": "array", "uniqueItems": false, "maxItems": 9 }),
        &json!([1, 1]),
    );
}

#[test]
fn repeated_objects_are_not_unique() {
    refused(
        &json!({ "type": "array", "uniqueItems": true, "maxItems": 9 }),
        &json!([{ "a": 1 }, { "a": 1 }]),
    );
}

#[test]
fn each_item_is_checked_and_named_by_its_position() {
    let schema = one(&json!({ "type": "array", "items": { "type": "integer", "minimum": 1 } }));
    assert_eq!(fields(&schema, &json!({ "x": [1, 0, 2] })), vec!["x.1"]);
}

#[test]
fn items_that_fit_their_schema_are_accepted() {
    accepted(
        &json!({ "type": "array", "items": { "type": "string", "maxLength": 2 } }),
        &json!(["a", "bc"]),
    );
}

#[test]
fn every_breaking_item_is_named() {
    let schema = one(&json!({ "type": "array", "items": { "type": "string" } }));
    assert_eq!(fields(&schema, &json!({ "x": [1, "a", 2] })), vec!["x.0", "x.2"]);
}

#[test]
fn a_field_of_an_item_is_named_by_dotted_path() {
    let schema = json!({
        "type": "object",
        "properties": {
            "items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": { "key": { "type": "string", "pattern": "^[a-z]+$" } },
                    "required": ["key"],
                },
            },
        },
    });
    let input = json!({ "items": [{ "key": "ok" }, { "key": "Not OK" }] });
    assert_eq!(fields(&schema, &input), vec!["items.1.key"]);
}

#[test]
fn a_missing_field_of_an_item_is_named_by_dotted_path() {
    let schema = json!({
        "type": "object",
        "properties": {
            "items": {
                "type": "array",
                "items": { "type": "object", "properties": { "key": { "type": "string" } }, "required": ["key"] },
            },
        },
    });
    assert_eq!(fields(&schema, &json!({ "items": [{}] })), vec!["items.0.key"]);
}

// --- objects ------------------------------------------------------------

#[test]
fn a_missing_required_field_is_named() {
    let schema = json!({ "type": "object", "properties": { "a": { "type": "string" } }, "required": ["a"] });
    assert_eq!(fields(&schema, &json!({})), vec!["a"]);
}

#[test]
fn a_given_required_field_is_accepted() {
    let schema = json!({ "type": "object", "properties": { "a": { "type": "string" } }, "required": ["a"] });
    assert_eq!(fields(&schema, &json!({ "a": "x" })), Vec::<String>::new());
}

#[test]
fn a_missing_optional_field_is_accepted() {
    let schema = json!({ "type": "object", "properties": { "a": { "type": "string", "minLength": 3 } } });
    assert_eq!(fields(&schema, &json!({})), Vec::<String>::new());
}

#[test]
fn an_unknown_field_is_refused_under_its_name() {
    let schema = json!({
        "type": "object",
        "properties": { "a": { "type": "string" } },
        "additionalProperties": false,
    });
    assert_eq!(fields(&schema, &json!({ "a": "x", "b": 1 })), vec!["b"]);
}

#[test]
fn an_unknown_field_is_accepted_without_additional_properties() {
    let schema = json!({ "type": "object", "properties": { "a": { "type": "string" } } });
    assert_eq!(fields(&schema, &json!({ "b": 1 })), Vec::<String>::new());
}

#[test]
fn an_unknown_field_is_accepted_when_additional_properties_is_true() {
    let schema = json!({ "type": "object", "properties": {}, "additionalProperties": true });
    assert_eq!(fields(&schema, &json!({ "b": 1 })), Vec::<String>::new());
}

#[test]
fn an_extra_field_fitting_the_additional_schema_is_accepted() {
    let schema = json!({ "type": "object", "properties": {}, "additionalProperties": { "type": "integer" } });
    assert_eq!(fields(&schema, &json!({ "b": 1 })), Vec::<String>::new());
}

#[test]
fn an_extra_field_breaking_the_additional_schema_is_named() {
    let schema = json!({ "type": "object", "properties": {}, "additionalProperties": { "type": "integer" } });
    assert_eq!(fields(&schema, &json!({ "b": "one" })), vec!["b"]);
}

#[test]
fn a_declared_field_is_not_checked_against_the_additional_schema() {
    let schema = json!({
        "type": "object",
        "properties": { "a": { "type": "string" } },
        "additionalProperties": { "type": "integer" },
    });
    assert_eq!(fields(&schema, &json!({ "a": "x" })), Vec::<String>::new());
}

#[test]
fn a_nested_field_is_named_by_dotted_path() {
    let schema = one(&json!({
        "type": "object",
        "properties": { "b": { "type": "integer", "maximum": 3 } },
    }));
    assert_eq!(fields(&schema, &json!({ "x": { "b": 4 } })), vec!["x.b"]);
}

#[test]
fn a_nested_missing_field_is_named_by_dotted_path() {
    let schema = one(&json!({ "type": "object", "properties": { "b": { "type": "integer" } }, "required": ["b"] }));
    assert_eq!(fields(&schema, &json!({ "x": {} })), vec!["x.b"]);
}

#[test]
fn a_nested_unknown_field_is_named_by_dotted_path() {
    let schema = one(&json!({ "type": "object", "properties": {}, "additionalProperties": false }));
    assert_eq!(fields(&schema, &json!({ "x": { "c": 1 } })), vec!["x.c"]);
}

#[test]
fn every_broken_field_is_reported() {
    let schema = json!({
        "type": "object",
        "properties": {
            "a": { "type": "string", "minLength": 2 },
            "b": { "type": "integer", "minimum": 0 },
            "c": { "type": "string" },
        },
        "required": ["c"],
    });
    assert_eq!(fields(&schema, &json!({ "a": "x", "b": -1 })), vec!["a", "b", "c"]);
}

#[test]
fn a_fitting_input_has_no_error() {
    let schema = json!({
        "type": "object",
        "properties": {
            "name": { "type": "string", "pattern": "^[a-z]+$", "minLength": 1, "maxLength": 8 },
            "count": { "type": "integer", "minimum": 0, "maximum": 9 },
            "tags": { "type": "array", "items": { "type": "string" }, "maxItems": 3, "uniqueItems": true, "maxItems": 9 },
        },
        "required": ["name"],
        "additionalProperties": false,
    });
    let input = json!({ "name": "abc", "count": 9, "tags": ["a", "b"] });
    assert_eq!(input_errors(&schema, &object(&input)), Vec::new());
}

// --- annotations --------------------------------------------------------

#[test]
fn annotations_are_not_enforced() {
    accepted(
        &json!({
            "type": "string",
            "title": "T",
            "description": "D",
            "default": "d",
            "examples": ["e"],
            "format": "date",
            "readOnly": true,
            "writeOnly": true,
            "deprecated": true,
            "$comment": "c",
        }),
        &json!("not a date"),
    );
}

// --- messages -----------------------------------------------------------

/// The messages for `x` (declared as `property`) set to `value`.
fn messages(property: &Value, value: &Value) -> Vec<String> {
    input_errors(&one(property), &object(&json!({ "x": value })))
        .into_iter()
        .map(|error| error.message)
        .collect()
}

#[test]
fn a_message_names_the_field_and_the_rule_in_german() {
    let cases = [
        (
            json!({ "type": "string", "maxLength": 3 }),
            json!("abcd"),
            "hat höchstens 3 Zeichen.",
        ),
        (
            json!({ "type": "string", "minLength": 3 }),
            json!("ab"),
            "hat mindestens 3 Zeichen.",
        ),
        (
            json!({ "type": "string", "pattern": "^a$" }),
            json!("b"),
            "hat nicht das verlangte Format.",
        ),
        (json!({ "enum": ["a"] }), json!("b"), "hat keinen der erlaubten Werte."),
        (json!({ "const": "a" }), json!("b"), "hat nicht den festen Wert."),
        (
            json!({ "type": "integer", "minimum": 2 }),
            json!(1),
            "ist mindestens 2.",
        ),
        (json!({ "type": "integer", "maximum": 2 }), json!(3), "ist höchstens 2."),
        (
            json!({ "type": "integer", "exclusiveMinimum": 2 }),
            json!(2),
            "ist größer als 2.",
        ),
        (
            json!({ "type": "integer", "exclusiveMaximum": 2 }),
            json!(2),
            "ist kleiner als 2.",
        ),
    ];
    for (property, value, rule) in cases {
        assert_eq!(
            messages(&property, &value),
            [format!("Das Feld „x“ {rule}")],
            "{property}"
        );
    }
}

#[test]
fn a_wrong_type_and_a_list_rule_are_named_in_german() {
    let cases = [
        (
            json!({ "type": "array", "minItems": 2 }),
            json!([1]),
            "hat mindestens 2 Einträge.",
        ),
        (
            json!({ "type": "array", "maxItems": 1 }),
            json!([1, 2]),
            "hat höchstens 1 Einträge.",
        ),
        (
            json!({ "type": "array", "uniqueItems": true, "maxItems": 9 }),
            json!([1, 1]),
            "enthält einen Eintrag doppelt.",
        ),
        (json!({ "type": "string" }), json!(true), "muss Text sein."),
        (json!({ "type": "integer" }), json!("a"), "muss eine ganze Zahl sein."),
        (json!({ "type": "number" }), json!("a"), "muss eine Zahl sein."),
        (json!({ "type": "boolean" }), json!("a"), "muss wahr oder falsch sein."),
        (json!({ "type": "object" }), json!("a"), "muss ein Objekt sein."),
        (json!({ "type": "array" }), json!("a"), "muss eine Liste sein."),
        (json!({ "type": "null" }), json!("a"), "muss leer sein."),
        (
            json!({ "type": ["integer", "null"] }),
            json!("a"),
            "muss eine ganze Zahl oder leer sein.",
        ),
    ];
    for (property, value, rule) in cases {
        assert_eq!(
            messages(&property, &value),
            [format!("Das Feld „x“ {rule}")],
            "{property}"
        );
    }
}

#[test]
fn a_missing_and_an_unknown_field_are_named_in_german() {
    let schema = json!({ "type": "object", "properties": {}, "required": ["r"], "additionalProperties": false });
    let messages: Vec<String> = input_errors(&schema, &object(&json!({ "u": 1 })))
        .into_iter()
        .map(|error| error.message)
        .collect();
    assert_eq!(messages, ["Das Feld „r“ fehlt.", "Das Feld „u“ ist unbekannt."]);
}

#[test]
fn every_error_has_a_message() {
    let errors = input_errors(
        &one(&json!({ "type": "string", "minLength": 3 })),
        &object(&json!({ "x": "a" })),
    );
    assert_eq!(errors.len(), 1);
    assert_ne!(errors[0].message.trim(), "");
}

#[test]
fn no_message_contains_the_given_value() {
    const VALUE: &str = "Secret-Value-4711";
    let schema = json!({
        "type": "object",
        "properties": {
            "enum": { "type": "string", "enum": ["a"] },
            "const": { "const": "a" },
            "pattern": { "type": "string", "pattern": "^[a-z]+$" },
            "long": { "type": "string", "maxLength": 3 },
            "short": { "type": "string", "minLength": 40 },
            "type": { "type": "integer" },
            "list": { "type": "array", "items": { "type": "integer" } },
            "unique": { "type": "array", "uniqueItems": true, "maxItems": 9 },
            "small": { "type": "integer", "maximum": 1 },
        },
        "additionalProperties": false,
    });
    let input = json!({
        "enum": VALUE,
        "const": VALUE,
        "pattern": VALUE,
        "long": VALUE,
        "short": VALUE,
        "type": VALUE,
        "list": [VALUE],
        "unique": [VALUE, VALUE],
        "small": 4_711_000,
        "extra": VALUE,
    });
    let errors = input_errors(&schema, &object(&input));
    assert_eq!(errors.len(), 10, "{errors:?}");
    for error in errors {
        assert!(!error.message.contains(VALUE), "{error:?}");
        assert!(!error.message.contains("4711000"), "{error:?}");
    }
}

// --- schema_problems ----------------------------------------------------

/// Whether one problem names both `pointer` and `word`.
fn names(problems: &[String], pointer: &str, word: &str) -> bool {
    problems
        .iter()
        .any(|problem| problem.contains(pointer) && problem.contains(word))
}

#[test]
fn a_schema_of_supported_keywords_has_no_problem() {
    let schema = json!({
        "type": "object",
        "title": "T",
        "description": "D",
        "$comment": "c",
        "properties": {
            "a": { "type": "string", "pattern": "^[a-z]+$", "minLength": 1, "maxLength": 3, "format": "date" },
            "b": { "type": "integer", "minimum": 0, "maximum": 9, "exclusiveMinimum": -1, "exclusiveMaximum": 10 },
            "c": { "type": ["string", "null"], "enum": ["x", null], "default": null, "examples": ["x"] },
            "d": {
                "type": "array",
                "items": { "type": "object", "properties": { "e": { "const": 1 } }, "required": ["e"] },
                "minItems": 0,
                "maxItems": 5,
                "uniqueItems": true,
            },
            "f": { "type": "boolean", "readOnly": true, "writeOnly": false, "deprecated": true },
            "g": { "type": "object", "additionalProperties": { "type": "integer" } },
        },
        "required": ["a"],
        "additionalProperties": false,
    });
    assert_eq!(schema_problems(&schema), Vec::<String>::new());
}

#[test]
fn an_unknown_top_level_keyword_is_a_problem() {
    let problems = schema_problems(&json!({ "type": "object", "properties": {}, "oneOf": [] }));
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(problems[0].contains("oneOf"), "{problems:?}");
}

#[test]
fn an_unknown_keyword_of_a_property_is_named_with_its_pointer() {
    let schema = json!({ "type": "object", "properties": { "a": { "type": "integer", "multipleOf": 2 } } });
    let problems = schema_problems(&schema);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(names(&problems, "/properties/a", "multipleOf"), "{problems:?}");
}

#[test]
fn an_unknown_keyword_of_an_item_schema_is_named_with_its_pointer() {
    let schema = json!({
        "type": "object",
        "properties": {
            "list": { "type": "array", "items": { "type": "object", "patternProperties": { "^x": {} } } },
        },
    });
    let problems = schema_problems(&schema);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(
        names(&problems, "/properties/list/items", "patternProperties"),
        "{problems:?}"
    );
}

#[test]
fn an_unknown_keyword_of_a_nested_property_is_named_with_its_pointer() {
    let schema = json!({
        "type": "object",
        "properties": {
            "a": { "type": "object", "properties": { "b": { "type": "string", "anyOf": [] } } },
        },
    });
    let problems = schema_problems(&schema);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(names(&problems, "/properties/a/properties/b", "anyOf"), "{problems:?}");
}

#[test]
fn an_unknown_keyword_of_the_additional_schema_is_a_problem() {
    let schema = json!({ "type": "object", "properties": {}, "additionalProperties": { "not": {} } });
    let problems = schema_problems(&schema);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(names(&problems, "/additionalProperties", "not"), "{problems:?}");
}

#[test]
fn every_unknown_keyword_is_a_problem() {
    let schema = json!({
        "type": "object",
        "properties": {
            "a": { "type": "integer", "multipleOf": 2 },
            "b": { "type": "string", "allOf": [] },
        },
    });
    assert_eq!(schema_problems(&schema).len(), 2);
}

#[test]
fn a_property_named_like_a_keyword_is_no_problem() {
    let schema = json!({
        "type": "object",
        "properties": { "oneOf": { "type": "string" }, "multipleOf": { "type": "integer" } },
    });
    assert_eq!(schema_problems(&schema), Vec::<String>::new());
}

#[test]
fn values_of_annotations_and_const_are_no_schema() {
    let schema = json!({
        "type": "object",
        "properties": {
            "a": { "type": "object", "default": { "oneOf": 1 }, "examples": [{ "anyOf": 2 }] },
            "b": { "const": { "multipleOf": 3 }, "enum": [{ "not": 4 }] },
        },
    });
    assert_eq!(schema_problems(&schema), Vec::<String>::new());
}

#[test]
fn a_pattern_that_does_not_compile_is_a_problem() {
    let schema = json!({ "type": "object", "properties": { "a": { "type": "string", "pattern": "([a-z" } } });
    let problems = schema_problems(&schema);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(names(&problems, "/properties/a", "pattern"), "{problems:?}");
}

#[test]
fn a_broken_pattern_of_an_item_is_a_problem() {
    let schema = json!({
        "type": "object",
        "properties": { "l": { "type": "array", "items": { "type": "string", "pattern": "a{2,1}" } } },
    });
    let problems = schema_problems(&schema);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(names(&problems, "/properties/l/items", "pattern"), "{problems:?}");
}

#[test]
fn an_integer_one_above_a_bound_of_two_to_the_53_is_refused() {
    // As f64 both are 2^53, so only the exact comparison refuses it.
    refused(
        &json!({ "type": "integer", "maximum": 9_007_199_254_740_992_u64 }),
        &json!(9_007_199_254_740_993_u64),
    );
}

#[test]
fn an_enum_compares_a_whole_number_with_a_fraction_by_value() {
    accepted(&json!({ "type": "number", "enum": [1.0] }), &json!(1));
}

#[test]
fn a_whole_number_and_the_same_fraction_are_one_item() {
    refused(
        &json!({ "type": "array", "uniqueItems": true, "maxItems": 9 }),
        &json!([1, 1.0]),
    );
}

#[test]
fn unique_items_without_a_maximum_count_is_a_problem() {
    let schema = json!({ "type": "object", "properties": { "l": { "type": "array", "uniqueItems": true } } });
    let problems = schema_problems(&schema);
    assert_eq!(problems.len(), 1, "{problems:?}");
    assert!(names(&problems, "/properties/l", "maxItems"), "{problems:?}");
}

#[test]
fn unique_items_off_needs_no_maximum_count() {
    let schema = json!({ "type": "object", "properties": { "l": { "type": "array", "uniqueItems": false } } });
    assert_eq!(schema_problems(&schema), Vec::<String>::new());
}

#[test]
fn a_list_over_its_maximum_count_is_not_compared_pairwise() {
    let property = json!({ "type": "array", "uniqueItems": true, "maxItems": 2 });
    let messages = messages(&property, &json!([1, 1, 1]));
    assert_eq!(messages, ["Das Feld „x“ hat höchstens 2 Einträge."]);
}

#[test]
fn a_list_at_its_maximum_count_is_compared_pairwise() {
    refused(
        &json!({ "type": "array", "uniqueItems": true, "maxItems": 2 }),
        &json!([1, 1]),
    );
}

#[test]
fn a_keyword_value_of_the_wrong_kind_is_a_problem() {
    let wrong = [
        ("minLength", json!(1.5)),
        ("maxLength", json!(-1)),
        ("minItems", json!("1")),
        ("maxItems", json!(null)),
        ("minimum", json!("0")),
        ("maximum", json!([])),
        ("exclusiveMinimum", json!(true)),
        ("exclusiveMaximum", json!({})),
        ("uniqueItems", json!(1)),
        ("pattern", json!(1)),
        ("enum", json!("a")),
        ("required", json!("a")),
        ("items", json!([{ "type": "string" }])),
        ("properties", json!([])),
        ("additionalProperties", json!(0)),
        ("type", json!("text")),
        ("type", json!([])),
        ("type", json!(["string", "text"])),
        ("type", json!(1)),
    ];
    for (keyword, value) in wrong {
        let mut property = serde_json::Map::new();
        property.insert(keyword.to_owned(), value.clone());
        // Nested: the type of a top-level property is `check_schema`'s.
        let schema =
            json!({ "type": "object", "properties": { "o": { "type": "object", "properties": { "a": property } } } });
        let problems = schema_problems(&schema);
        assert!(
            names(&problems, "/properties/o/properties/a", keyword),
            "{keyword} {value}: {problems:?}"
        );
    }
}

#[test]
fn keyword_values_of_the_right_kind_are_no_problem() {
    let schema = json!({
        "type": "object",
        "properties": {
            "a": { "type": ["integer", "null"], "minimum": 1.5, "maximum": 2, "exclusiveMinimum": 0, "exclusiveMaximum": 3 },
            "b": { "type": "array", "items": { "type": "string" }, "minItems": 0, "maxItems": 2, "uniqueItems": true },
            "c": { "type": "object", "properties": {}, "required": [], "additionalProperties": { "type": "integer" } },
            "d": { "type": "string", "enum": ["x"], "pattern": "x", "minLength": 0, "maxLength": 1 },
        },
        "additionalProperties": false,
    });
    assert_eq!(schema_problems(&schema), Vec::<String>::new());
}

#[test]
fn the_type_of_a_top_level_property_is_left_to_the_registry_check() {
    // `check_schema` names it as `UntypedProperty`; one report is enough.
    let schema = json!({ "type": "object", "properties": { "a": { "type": "text" } } });
    assert_eq!(schema_problems(&schema), Vec::<String>::new());
}

#[test]
fn the_type_of_a_nested_property_is_checked() {
    let schema = json!({ "type": "object", "properties": { "a": { "type": "object", "properties": { "b": { "type": "text" } } } } });
    let problems = schema_problems(&schema);
    assert!(names(&problems, "/properties/a/properties/b", "type"), "{problems:?}");
}
