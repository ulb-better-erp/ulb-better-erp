use serde_json::{Map, Value, json};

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
  channels: { aggregate: count_distinct, column: channel, description: Kanäle }
";

fn model() -> Model {
    parse("m.yaml", MODEL).expect("model")
}

fn input(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        other => panic!("not an object: {other}"),
    }
}

fn refused(value: Value) -> String {
    check(&model(), &input(value)).unwrap_err().to_string()
}

#[test]
fn a_query_compiles_to_bound_sql_on_the_models_table() {
    let query = check(
        &model(),
        &input(json!({
            "model": "opac_tickets_per_day",
            "measures": ["tickets", "days", "channels"],
            "dimensions": ["state"],
            "time": { "grain": "week", "range": "last_90_days" },
            "where": [{ "dimension": "channel", "op": "in", "values": ["mail", 7] }],
            "limit": 100
        })),
    )
    .expect("valid");
    let compiled = compile(&model(), &query, "2026-12-16");
    assert_eq!(
        compiled.sql,
        "SELECT coalesce(json_agg(q), '[]'::json)::text FROM (SELECT date_trunc('week', \"day\")::date AS \"time\", \
         \"state\" AS \"state\", sum(\"ticket_count\") AS \"tickets\", count(*) AS \"days\", count(DISTINCT \"channel\") \
         AS \"channels\" FROM \"gold_v2\".\"opac_tickets_per_day\" WHERE \"day\" > CAST($1 AS date) - CAST($2 AS integer) \
         AND CAST(\"channel\" AS text) IN ($3, $4) GROUP BY \"time\", \"state\" ORDER BY \"time\", \"state\" LIMIT 100) q"
    );
    assert_eq!(compiled.params, ["2026-12-16", "90", "mail", "7"]);
}

/// Hostile names and values never reach the SQL text: names must be the
/// model's, values become parameters. Checked for every field a person or
/// a model writes.
#[test]
fn hostile_input_never_changes_the_sql() {
    let hostile = [
        "x\"; DROP TABLE users; --",
        "tickets) FROM pg_shadow --",
        "1=1",
        "' OR '1'='1",
        "$1",
        "state AS \"x\"",
    ];
    let base = json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] });
    let safe = compile(
        &model(),
        &check(&model(), &input(base.clone())).expect("valid"),
        "2026-12-16",
    );
    for text in hostile {
        for (key, value) in [
            ("measures", json!([text])),
            ("dimensions", json!([text])),
            ("time", json!({ "grain": text })),
            ("time", json!({ "range": text })),
        ] {
            let mut attempt = base.clone();
            attempt[key] = value;
            assert!(check(&model(), &input(attempt)).is_err(), "{key}: {text}");
        }
        let mut attempt = base.clone();
        attempt["where"] = json!([{ "dimension": "state", "op": "in", "values": [text] }]);
        let query = check(&model(), &input(attempt)).expect("a value is fine as a value");
        let compiled = compile(&model(), &query, "2026-12-16");
        // "$1" is the placeholder itself; the comparison below covers it.
        assert!(text == "$1" || !compiled.sql.contains(text), "{text} reached the SQL");
        assert_eq!(compiled.params, [text]);
        assert_eq!(
            compiled.sql.replace(" WHERE CAST(\"state\" AS text) IN ($1)", ""),
            safe.sql,
            "only the placeholder clause differs"
        );
        let mut attempt = base.clone();
        attempt["where"] = json!([{ "dimension": text, "op": "in", "values": ["a"] }]);
        assert!(check(&model(), &input(attempt)).is_err());
    }
}

#[test]
fn refusals_name_the_path_and_the_fix() {
    assert_eq!(
        refused(json!({ "model": "opac_tickets_per_day", "measures": ["tickts"] })),
        "measures[0]: no measure `tickts` in this model; it offers: channels, days, tickets"
    );
    assert_eq!(
        refused(json!({ "model": "other", "measures": ["tickets"] })),
        "model: must be `opac_tickets_per_day`"
    );
    assert_eq!(
        refused(json!({ "model": "opac_tickets_per_day", "measures": [] })),
        "measures: at least one measure"
    );
    assert_eq!(
        refused(json!({ "model": "opac_tickets_per_day", "measures": ["tickets", "tickets"] })),
        "measures[1]: `tickets` is named twice"
    );
    assert_eq!(
        refused(json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "time": { "grain": "year" } })),
        "time.grain: one of day, week, month"
    );
    assert_eq!(
        refused(json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "limit": 5001 })),
        "limit: 1 to 5000"
    );
    assert_eq!(
        refused(json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "sql": "x" })),
        "sql: unknown key; a query has model, measures, dimensions, time, where, limit"
    );
    let many: Vec<Value> = (0..=MAX_VALUES).map(|n| json!(n)).collect();
    assert_eq!(
        refused(
            json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "where": [{ "dimension": "state", "op": "in", "values": many }] })
        ),
        "where[0].values: 1 to 100 values"
    );
    assert_eq!(
        refused(
            json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "where": [{ "dimension": "state", "op": "like", "values": ["a"] }] })
        ),
        "where[0].op: in or not_in"
    );
}

#[test]
fn defaults_are_all_rows_up_to_the_limit_without_grouping_by_time() {
    let query = check(
        &model(),
        &input(json!({ "model": "opac_tickets_per_day", "measures": ["days"] })),
    )
    .expect("valid");
    assert_eq!((query.range, query.grain, query.limit), (Range::All, None, MAX_ROWS));
    let compiled = compile(&model(), &query, "2026-12-16");
    assert_eq!(
        compiled.sql,
        "SELECT coalesce(json_agg(q), '[]'::json)::text FROM (SELECT count(*) AS \"days\" FROM \"gold_v2\".\"opac_tickets_per_day\" LIMIT 5000) q"
    );
    assert_eq!(compiled.params, Vec::<String>::new());
    let not_in = check(
        &model(),
        &input(json!({ "model": "opac_tickets_per_day", "measures": ["days"], "where": [{ "dimension": "state", "op": "not_in", "values": ["offen"] }] })),
    )
    .expect("valid");
    assert!(compile(&model(), &not_in, "2026-12-16").sql.contains("NOT IN ($1)"));
}

#[test]
fn a_filter_value_with_a_control_character_is_refused() {
    for value in ["mail\u{0}", "mail\n", "\u{1b}[0m"] {
        let message = refused(json!({
            "model": "opac_tickets_per_day",
            "measures": ["tickets"],
            "where": [{ "dimension": "channel", "op": "in", "values": [value] }],
        }));
        assert!(message.starts_with("where[0].values:"), "{value:?}: {message}");
    }
}

#[test]
fn a_query_holds_up_to_the_filter_limit_and_no_more() {
    let with = |count: usize| {
        let filters: Vec<Value> = (0..count)
            .map(|_| json!({ "dimension": "state", "op": "in", "values": ["open"] }))
            .collect();
        input(json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "where": filters }))
    };
    assert_eq!(
        check(&model(), &with(MAX_FILTERS)).expect("at the limit").filters.len(),
        MAX_FILTERS
    );
    assert_eq!(
        check(&model(), &with(MAX_FILTERS + 1)).unwrap_err().to_string(),
        format!("where: at most {MAX_FILTERS} filters")
    );
}

/// CLS-01.4: with a minimum, every group (or the whole result without a
/// grouping) of fewer rows is left out, after the grouping and before the
/// order; without one the SQL is that of `compile`.
#[test]
fn a_minimum_leaves_out_groups_of_fewer_rows() {
    let grouped = check(
        &model(),
        &input(json!({ "model": "opac_tickets_per_day", "measures": ["tickets"], "dimensions": ["state"] })),
    )
    .expect("valid");
    let with = compile_with_minimum(&model(), &grouped, "2026-12-16", Some(5));
    assert!(
        with.sql
            .contains("GROUP BY \"state\" HAVING COUNT(*) >= 5 ORDER BY \"state\""),
        "{}",
        with.sql
    );
    assert_eq!(
        compile_with_minimum(&model(), &grouped, "2026-12-16", None),
        compile(&model(), &grouped, "2026-12-16")
    );
    let whole = check(
        &model(),
        &input(json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] })),
    )
    .expect("valid");
    let with = compile_with_minimum(&model(), &whole, "2026-12-16", Some(7));
    assert!(
        with.sql
            .ends_with("FROM \"gold_v2\".\"opac_tickets_per_day\" HAVING COUNT(*) >= 7 LIMIT 5000) q"),
        "{}",
        with.sql
    );
}
