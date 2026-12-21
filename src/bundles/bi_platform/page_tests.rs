use std::collections::BTreeMap;

use serde_json::json;

use super::{MAX_FILTER_VALUE, chosen, filtered};

fn values(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
        .collect()
}

#[test]
fn a_filter_adds_a_condition_only_to_tiles_of_its_model() {
    let query = json!({ "model": "tickets", "measures": ["n"], "where": [{ "dimension": "state", "op": "eq", "values": ["offen"] }] });
    let chosen = values(&[
        ("tickets.channel", "Mail"),
        ("other.channel", "Portal"),
        ("tickets.state", ""),
    ]);
    let input = filtered(&query, &chosen);
    assert_eq!(
        input["where"],
        json!([
            { "dimension": "state", "op": "eq", "values": ["offen"] },
            { "dimension": "channel", "op": "in", "values": ["Mail"] }
        ])
    );
    let untouched = filtered(&json!({ "model": "tickets" }), &values(&[("other.x", "1")]));
    assert!(!untouched.contains_key("where"));
    assert!(filtered(&json!("no object"), &chosen).is_empty());
}

#[test]
fn a_chosen_value_comes_from_the_address_else_from_the_default() {
    let spec = json!({ "filters": [
        { "dimension": "tickets.channel", "default": "Mail" },
        { "dimension": "tickets.state", "default": null },
        { "dimension": "tickets.day" }
    ] });
    assert_eq!(chosen(&spec, &values(&[])), values(&[("tickets.channel", "Mail")]));
    assert_eq!(
        chosen(
            &spec,
            &values(&[
                ("tickets.state", "offen"),
                ("tickets.channel", "Portal"),
                ("unknown.x", "1")
            ])
        ),
        values(&[("tickets.channel", "Portal"), ("tickets.state", "offen")])
    );
    assert!(chosen(&json!({}), &values(&[("a.b", "c")])).is_empty());
}

#[test]
fn a_chosen_value_longer_than_its_limit_falls_back_to_the_default() {
    let spec = json!({ "filters": [{ "dimension": "tickets.channel", "default": "Mail" }] });
    let long = "ä".repeat(MAX_FILTER_VALUE);
    assert_eq!(
        chosen(&spec, &values(&[("tickets.channel", &long)])),
        values(&[("tickets.channel", &long)])
    );
    let longer = "ä".repeat(MAX_FILTER_VALUE + 1);
    assert_eq!(
        chosen(&spec, &values(&[("tickets.channel", &longer)])),
        values(&[("tickets.channel", "Mail")])
    );
}
