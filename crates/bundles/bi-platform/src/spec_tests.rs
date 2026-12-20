use serde_json::{Value, json};

use super::*;
use crate::semantic::parse;

const MODEL: &str = "model: opac_tickets_per_day
dataset: opac_tickets_per_day
table: gold_v2.opac_tickets_per_day
description: Tickets
time: { column: day, grains: [day, week, month] }
dimensions:
  state: { column: state, description: Zustand }
  channel: { column: channel, description: Kanal }
measures:
  tickets: { aggregate: sum, column: ticket_count, description: Anzahl }
  days: { aggregate: count, description: Tage }
";

fn models() -> Vec<Model> {
    vec![parse("m.yaml", MODEL).expect("model")]
}

fn check(spec: &Value) -> Result<Spec, Vec<String>> {
    let models = models();
    validate(spec, |name| models.iter().find(|model| model.name == name))
        .map_err(|errors| errors.iter().map(ToString::to_string).collect())
}

/// Every example in `fixtures/specs/`: `expect` lists the messages (each a
/// prefix of one refusal, in order) or is empty for a valid spec.
#[test]
fn every_example_validates_or_fails_with_its_messages() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/specs");
    let mut seen = 0;
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .expect("fixtures")
        .map(|entry| entry.expect("entry").path())
        .collect();
    entries.sort();
    for path in entries {
        let example: Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read")).expect("JSON");
        let expected: Vec<&str> = example["expect"]
            .as_array()
            .expect("expect")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let got = check(&example["spec"]).err().unwrap_or_default();
        assert_eq!(got.len(), expected.len(), "{}: {got:#?}", path.display());
        for (message, prefix) in got.iter().zip(&expected) {
            assert!(
                message.starts_with(prefix),
                "{}: `{message}` should start with `{prefix}`",
                path.display()
            );
        }
        seen += 1;
    }
    assert!(seen >= 10, "{seen} examples");
}

#[test]
fn a_valid_spec_names_its_models_and_tiles() {
    let spec = check(&json!({
        "spec": SPEC, "title": "Tickets",
        "filters": [{ "dimension": "opac_tickets_per_day.channel", "default": null }],
        "tiles": [{
            "id": "t1", "title": "Pro Woche",
            "query": { "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"], "time": { "grain": "week" } },
            "chart": { "kind": "line", "x": "time", "y": "tickets", "color": "channel" }
        }]
    }))
    .expect("valid");
    assert_eq!(spec.models().into_iter().collect::<Vec<_>>(), ["opac_tickets_per_day"]);
    assert_eq!(spec.tiles[0].chart.kind, Kind::Line);
    assert_eq!(spec.filters[0].dimension, "channel");
}

#[test]
fn a_model_the_author_may_not_use_is_a_missing_one() {
    let spec = json!({
        "spec": SPEC, "title": "x",
        "tiles": [{ "id": "t1", "title": "t", "query": { "model": "opac_tickets_per_day", "measures": ["tickets"] }, "chart": { "kind": "kpi", "y": "tickets" } }]
    });
    let errors = validate(&spec, |_| None).unwrap_err();
    assert_eq!(errors.len(), 1);
    assert!(
        errors[0]
            .to_string()
            .starts_with("tiles[0].query.model: no model `opac_tickets_per_day`")
    );
}

#[test]
fn every_kind_has_a_key_and_slots() {
    for (kind, key) in Kind::ALL {
        assert_eq!(Kind::parse(key), Some(kind));
        assert_eq!(kind.key(), key);
    }
    assert_eq!(Kind::parse("donut"), None);
}

#[test]
fn models_named_reads_a_stored_spec_without_validating() {
    let stored = json!({
        "tiles": [{ "query": { "model": "a" } }, { "query": { "model": "b" } }, { "query": {} }],
        "filters": [{ "dimension": "c.x" }, { "dimension": "broken" }]
    });
    assert_eq!(models_named(&stored).into_iter().collect::<Vec<_>>(), ["a", "b", "c"]);
    assert!(models_named(&json!("no object")).is_empty());
}

#[test]
fn diff_matches_tiles_by_id() {
    let old =
        json!({ "title": "A", "tiles": [{ "id": "t1", "title": "x", "query": {}, "chart": {} }, { "id": "t2" }] });
    let new = json!({ "title": "B", "tiles": [{ "id": "t1", "title": "y", "query": {}, "chart": { "kind": "bar" } }, { "id": "t3" }] });
    let changes: Vec<(String, &str)> = diff(&old, &new)
        .into_iter()
        .map(|change| (change.path, change.kind))
        .collect();
    assert_eq!(
        changes,
        [
            ("title".to_owned(), "changed"),
            ("tiles.t1.title".to_owned(), "changed"),
            ("tiles.t1.chart".to_owned(), "changed"),
            ("tiles.t2".to_owned(), "removed"),
            ("tiles.t3".to_owned(), "added"),
        ]
    );
    assert_eq!(diff(&old, &old), Vec::new());
}

#[test]
fn the_schema_names_the_format_and_every_kind() {
    let schema = schema();
    assert_eq!(schema["properties"]["spec"]["const"], SPEC);
    assert_eq!(schema["properties"]["tiles"]["maxItems"], MAX_TILES);
    let kinds = &schema["properties"]["tiles"]["items"]["properties"]["chart"]["properties"]["kind"]["enum"];
    assert_eq!(kinds.as_array().map(Vec::len), Some(Kind::ALL.len()));
    assert_eq!(
        schema["properties"]["tiles"]["items"]["properties"]["query"]["properties"]["limit"]["maximum"],
        5000
    );
}

/// One tile with `id`, `chart` and a weekly query, plus a channel filter
/// with `default`.
fn one_tile(id: &str, chart: &Value, default: &Value) -> Value {
    json!({
        "spec": SPEC, "title": "Tickets",
        "filters": [{ "dimension": "opac_tickets_per_day.channel", "default": default }],
        "tiles": [{
            "id": id, "title": "Pro Woche",
            "query": { "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["channel"], "time": { "grain": "week" } },
            "chart": chart
        }]
    })
}

#[test]
fn every_limit_of_a_tile_and_a_filter_holds_at_its_edge() {
    let line = json!({ "kind": "line", "x": "time", "y": "tickets", "color": "channel" });
    let id = "t".repeat(32);
    assert!(check(&one_tile(&id, &line, &Value::Null)).is_ok(), "an id of 32");
    assert!(
        check(&one_tile(&format!("{id}x"), &line, &Value::Null)).is_err(),
        "an id of 33"
    );
    let value = "v".repeat(query::MAX_VALUE);
    assert!(
        check(&one_tile("t1", &line, &json!(value))).is_ok(),
        "a default at the limit"
    );
    assert!(
        check(&one_tile("t1", &line, &json!(format!("{value}v")))).is_err(),
        "a default over the limit"
    );
    let dimension_as_time = json!({ "kind": "line", "x": "channel", "y": "tickets" });
    let errors = check(&one_tile("t1", &dimension_as_time, &Value::Null)).unwrap_err();
    assert!(
        errors.iter().any(|error| error.starts_with("tiles[0].chart.x:")),
        "only `time` goes on the time axis, even with a grain: {errors:?}"
    );
}
