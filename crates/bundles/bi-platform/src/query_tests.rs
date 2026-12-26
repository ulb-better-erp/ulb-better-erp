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
         AND CAST(\"channel\" AS text) IN ($3, $4) GROUP BY 1, 2 ORDER BY 1, 2 LIMIT 100) q"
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

/// CLS-01.4, #951: for a person who gets aggregates only, the statement
/// answers `null` when a group over all dimensions of the model (as text;
/// whatever the query groups or filters by) is below the minimum;
/// otherwise the rows of `compile`.
#[test]
fn a_guarded_query_counts_the_groups_of_all_dimensions_of_the_model() {
    let query = check(
        &model(),
        &input(json!({
            "model": "opac_tickets_per_day",
            "measures": ["tickets"],
            "dimensions": ["state"],
            "where": [{ "dimension": "state", "op": "not_in", "values": ["open"] }],
        })),
    )
    .expect("valid");
    let plain = compile(&model(), &query, "2026-12-16");
    let guarded = compile_guarded(&model(), &query, "2026-12-16", 5);
    assert_eq!(
        guarded.sql,
        format!(
            "SELECT CASE WHEN (SELECT count(*) FROM (SELECT 1 FROM \"gold_v2\".\"opac_tickets_per_day\" \
             GROUP BY CAST(\"channel\" AS text), CAST(\"state\" AS text) \
             HAVING count(*) BETWEEN 1 AND 4) small) > 0 THEN 'null' ELSE ({}) END",
            plain.sql
        )
    );
    // No time asked, so no day to count back from: the filters' values only.
    assert_eq!(guarded.params, plain.params);
    assert_eq!(guarded.params, ["open"]);
    // The minimum is never below two, whatever is passed.
    for least in [0, 1, 2] {
        assert!(
            compile_guarded(&model(), &query, "2026-12-16", least)
                .sql
                .contains("HAVING count(*) BETWEEN 1 AND 1) small"),
            "{least}"
        );
    }
    // Without grouping, grain or filter: the same groups.
    let whole = check(
        &model(),
        &input(json!({ "model": "opac_tickets_per_day", "measures": ["tickets"] })),
    )
    .expect("valid");
    assert!(compile_guarded(&model(), &whole, "2026-12-16", 7).sql.contains(
        "GROUP BY CAST(\"channel\" AS text), CAST(\"state\" AS text) HAVING count(*) BETWEEN 1 AND 6) small"
    ));
    // Two dimensions on one column are one group.
    let twice = MODEL.replace(
        "  channel:",
        "  status: { column: state, description: Status }\n  channel:",
    );
    let twice = parse("m.yaml", &twice).expect("model");
    assert!(
        compile_guarded(&twice, &whole, "2026-12-16", 5)
            .sql
            .contains("GROUP BY CAST(\"channel\" AS text), CAST(\"state\" AS text) HAVING")
    );
}

/// The slices of time a guard counts, for the guard's day as `$n`.
fn slices_of(n: usize) -> Vec<String> {
    let within = |days: u16| format!("\"day\" > CAST(${n} AS date) - {days}");
    vec![
        format!("count(*) FILTER (WHERE {})", within(7)),
        format!("count(*) FILTER (WHERE {} AND NOT {})", within(30), within(7)),
        format!("count(*) FILTER (WHERE {} AND NOT {})", within(90), within(30)),
        format!("count(*) FILTER (WHERE {} AND NOT {})", within(365), within(90)),
        format!("count(*) FILTER (WHERE {} AND NOT {})", within(730), within(365)),
        format!("count(*) FILTER (WHERE NOT {} OR \"day\" IS NULL)", within(730)),
    ]
}

/// A query that names a range or a grain is counted per group and slice
/// of time between the offered ranges, whichever range it names; a week
/// is cut at the month as well.
#[test]
fn a_guarded_query_with_a_time_counts_every_slice_between_the_ranges() {
    let asked = |time: Value| {
        let query = check(
            &model(),
            &input(json!({
                "model": "opac_tickets_per_day",
                "measures": ["days"],
                "time": time,
                "where": [{ "dimension": "channel", "op": "in", "values": ["mail"] }],
            })),
        )
        .expect("valid");
        compile_guarded(&model(), &query, "2026-12-16", 5)
    };
    let having = |n: usize| {
        let small: Vec<String> = slices_of(n)
            .iter()
            .map(|count| format!("{count} BETWEEN 1 AND 4"))
            .collect();
        format!("HAVING {}) small", small.join(" OR "))
    };
    // A range: the query's own day and days, the filter's value, the
    // guard's day. Every range asks the same of the table.
    let ranged = asked(json!({ "range": "last_30_days" }));
    assert_eq!(ranged.params, ["2026-12-16", "30", "mail", "2026-12-16"]);
    let guard = format!(
        "GROUP BY CAST(\"channel\" AS text), CAST(\"state\" AS text) {}",
        having(4)
    );
    assert!(ranged.sql.contains(&guard), "{}\n{guard}", ranged.sql);
    assert!(asked(json!({ "range": "last_730_days" })).sql.contains(&guard));
    // A grain without a range: the filter's value, the guard's day.
    let monthly = asked(json!({ "grain": "month" }));
    assert_eq!(monthly.params, ["mail", "2026-12-16"]);
    let guard = format!(
        "GROUP BY CAST(\"channel\" AS text), CAST(\"state\" AS text), date_trunc('month', \"day\") {}",
        having(2)
    );
    assert!(monthly.sql.contains(&guard), "{}\n{guard}", monthly.sql);
    let weekly = asked(json!({ "grain": "week" }));
    let guard = format!(
        "GROUP BY CAST(\"channel\" AS text), CAST(\"state\" AS text), date_trunc('week', \"day\"), \
         date_trunc('month', \"day\") {}",
        having(2)
    );
    assert!(weekly.sql.contains(&guard), "{}\n{guard}", weekly.sql);
    // The slices are the offered ranges', whatever their order in the list.
    assert_eq!(cuts(), [7, 30, 90, 365, 730]);
}

/// A model without a time column has nothing to cut.
#[test]
fn a_guarded_query_of_a_model_without_time_counts_whole_groups() {
    let text = MODEL.replace("time: { column: day, grains: [day, week, month] }\n", "");
    let model = parse("m.yaml", &text).expect("model");
    let query = check(
        &model,
        &input(json!({ "model": "opac_tickets_per_day", "measures": ["days"], "dimensions": ["channel"] })),
    )
    .expect("valid");
    let guarded = compile_guarded(&model, &query, "2026-12-16", 5);
    assert_eq!(guarded.params, Vec::<String>::new());
    assert!(guarded.sql.contains(
        "GROUP BY CAST(\"channel\" AS text), CAST(\"state\" AS text) HAVING count(*) BETWEEN 1 AND 4) small"
    ));
}

/// `min` and `max` are one record's value in a group of any size: refused
/// for a person who gets aggregates only; every other aggregate passes.
#[test]
fn a_measure_that_is_one_records_value_is_no_aggregate() {
    let text = MODEL.replace(
        "  days:",
        "  latest: { aggregate: max, column: ticket_count, description: Meiste }\n  \
           least: { aggregate: min, column: ticket_count, description: Wenigste }\n  \
           mean: { aggregate: avg, column: ticket_count, description: Mittel }\n  days:",
    );
    let model = parse("m.yaml", &text).expect("model");
    let asked = |measures: Value| {
        let query = check(
            &model,
            &input(json!({ "model": "opac_tickets_per_day", "measures": measures })),
        )
        .expect("valid");
        aggregates_only(&model, &query).map_err(|error| error.to_string())
    };
    assert_eq!(asked(json!(["tickets", "days", "channels", "mean"])), Ok(()));
    for (measures, path) in [
        (json!(["latest"]), "measures[0]"),
        (json!(["tickets", "least"]), "measures[1]"),
    ] {
        let refused = asked(measures).unwrap_err();
        assert!(refused.starts_with(&format!("{path}: ")), "{refused}");
        assert!(refused.contains("single record"), "{refused}");
    }
    // Every aggregate a model may name is decided.
    let single: Vec<&str> = crate::semantic::Aggregate::ALL
        .iter()
        .filter(|(aggregate, _)| !hides_single_records(*aggregate))
        .map(|(_, key)| *key)
        .collect();
    assert_eq!(single, ["min", "max"]);
}
