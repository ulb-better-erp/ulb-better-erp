use super::*;
use std::fmt::Write as _;

const GOOD: &str = "model: opac_tickets_per_day
dataset: opac_tickets_per_day
table: gold_v2.opac_tickets_per_day
description: Tickets des OPAC je Tag
time: { column: day, grains: [day, week, month] }
dimensions:
  state: { column: state, description: Offen oder gelöst, synonyms: [Status] }
measures:
  tickets: { aggregate: sum, column: ticket_count, description: Anzahl Tickets, synonyms: [Tickets, Anzahl] }
  days: { aggregate: count, description: Tage mit Daten }
";

fn refused(text: &str) -> String {
    parse("m.yaml", text).unwrap_err().to_string()
}

#[test]
fn a_model_reads_with_its_fields() {
    let model = parse("m.yaml", GOOD).expect("valid");
    assert_eq!(
        (model.schema.as_str(), model.table.as_str()),
        ("gold_v2", "opac_tickets_per_day")
    );
    assert_eq!(model.measures["tickets"].aggregate, Aggregate::Sum);
    assert_eq!(model.measures["days"].column, None);
    assert_eq!(model.dimensions["state"].synonyms, ["Status"]);
    let time = model.time.expect("time");
    assert_eq!(
        time.grains.into_iter().collect::<Vec<_>>(),
        [Grain::Day, Grain::Week, Grain::Month]
    );
}

/// A measure is data, never SQL: an expression in any field is refused,
/// so the layer cannot re-derive what gold computes, and nothing reaches
/// SQL that is not a plain identifier.
#[test]
fn a_measure_is_one_plain_aggregate_never_sql() {
    for hostile in [
        "sum(ticket_count)",
        "ticket_count + 1",
        "ticket_count; DROP TABLE x",
        "\"Ticket\"",
        "case when a then b end",
        "Ticket_Count",
        "1count",
    ] {
        let text = GOOD.replace("column: ticket_count", &format!("column: '{hostile}'"));
        assert!(
            refused(&text).contains("lowercase letters"),
            "{hostile}: {}",
            refused(&text)
        );
    }
    let text = GOOD.replace("aggregate: sum", "aggregate: median");
    assert!(refused(&text).contains("sum, count"), "{}", refused(&text));
    let text = GOOD.replace("aggregate: sum", "aggregate: 'sum(x)'");
    assert!(refused(&text).contains("sum, count"));
    let text = GOOD.replace(", column: ticket_count", "");
    assert!(refused(&text).contains("only count counts rows"));
    let text = GOOD.replace("tickets: { aggregate", "tickets: { sql: 'sum(x)', aggregate");
    assert!(refused(&text).contains("unknown key"), "{}", refused(&text));
}

#[test]
fn bi_reads_gold_only() {
    for table in [
        "silver.t",
        "bronze.t",
        "public.users",
        "gold_v3.t",
        "gold_v2",
        "gold_v2.T",
        "gold_v1.a.b",
    ] {
        let text = GOOD.replace("gold_v2.opac_tickets_per_day", table);
        assert!(refused(&text).contains("BI reads gold only"), "{table}");
    }
}

#[test]
fn every_field_is_described_and_named_once() {
    let text = GOOD.replace(", description: Anzahl Tickets", "");
    assert!(
        refused(&text).contains("measures.tickets.description"),
        "{}",
        refused(&text)
    );
    let text = GOOD.replace("description: Tickets des OPAC je Tag\n", "");
    assert!(refused(&text).contains("m.yaml.description"));
    let text = GOOD.replace("  state:", "  tickets:");
    assert!(refused(&text).contains("not both"), "{}", refused(&text));
    let text = GOOD.replace("  state:", "  time:");
    assert!(refused(&text).contains("no field may be called"));
    let text = GOOD.replace("grains: [day, week, month]", "grains: [hour]");
    assert!(refused(&text).contains("day, week"));
    let text = GOOD.replace("grains: [day, week, month]", "grains: []");
    assert!(refused(&text).contains("at least one grain"));
    assert!(refused("model: a\n---\nmodel: b\n").contains("one YAML document"));
    let measures_only = GOOD.split("measures:").next().unwrap_or_default();
    assert!(refused(measures_only).contains("at least one measure"));
}

#[test]
fn a_layer_names_each_model_table_and_pipeline_table_once() {
    let model = parse("m.yaml", GOOD).expect("valid");
    let mut twin = model.clone();
    twin.name = "other".to_owned();
    assert_eq!(
        layer_problems(&[model.clone(), model.clone()], None),
        [
            "model `opac_tickets_per_day` is defined twice",
            "table gold_v2.opac_tickets_per_day has two models"
        ]
    );
    let declared = [GoldTable {
        schema: "gold_v1".to_owned(),
        table: "opac_tickets_per_day".to_owned(),
    }];
    assert_eq!(
        layer_problems(std::slice::from_ref(&model), Some(&declared)),
        [
            "model `opac_tickets_per_day`: no pipeline declares gold_v2.opac_tickets_per_day (or it lives in another class's schema)"
        ]
    );
    assert_eq!(layer_problems(&[twin], None), Vec::<String>::new());
}

/// Each aggregate and grain is written back as the key it was read from,
/// so a key reaching SQL (`date_trunc`) is always the one in the file.
#[test]
fn every_aggregate_and_grain_key_reads_back_as_itself() {
    for (aggregate, key) in Aggregate::ALL {
        assert_eq!(aggregate.key(), key);
        assert_eq!(Aggregate::parse(key), Some(aggregate));
    }
    for (grain, key) in Grain::ALL {
        assert_eq!(grain.key(), key);
        assert_eq!(Grain::parse(key), Some(grain));
    }
}

#[test]
fn a_synonym_is_a_text_of_one_to_100_characters() {
    for bad in ["''", "'   '", &format!("'{}'", "x".repeat(101))] {
        let text = GOOD.replace("synonyms: [Status]", &format!("synonyms: [{bad}]"));
        assert!(
            refused(&text).contains("texts of 1 to 100"),
            "{bad}: {}",
            refused(&text)
        );
    }
    let text = GOOD.replace("synonyms: [Status]", &format!("synonyms: ['{}']", "x".repeat(100)));
    assert!(parse("m.yaml", &text).is_ok());
}

#[test]
fn a_model_holds_up_to_the_field_limit_and_no_more() {
    let dimensions = |count: usize| {
        (0..count).fold(String::new(), |mut text, index| {
            let _ = writeln!(text, "  d{index}: {{ column: state, description: D }}");
            text
        })
    };
    let head = GOOD.split("dimensions:").next().unwrap_or_default();
    let tail = GOOD.split("measures:").nth(1).unwrap_or_default();
    let model = |count| format!("{head}dimensions:\n{}measures:{tail}", dimensions(count));
    let full = parse("m.yaml", &model(MAX_FIELDS)).expect("at the limit");
    assert_eq!(full.dimensions.len(), MAX_FIELDS);
    assert!(refused(&model(MAX_FIELDS + 1)).contains(&format!("at most {MAX_FIELDS}")));
}

#[test]
fn a_pipeline_table_matches_a_model_by_schema_and_table_both() {
    let model = parse("m.yaml", GOOD).expect("valid");
    let other_table = [GoldTable {
        schema: "gold_v2".to_owned(),
        table: "other".to_owned(),
    }];
    assert_eq!(
        layer_problems(std::slice::from_ref(&model), Some(&other_table)).len(),
        1
    );
    let same = [GoldTable {
        schema: "gold_v2".to_owned(),
        table: "opac_tickets_per_day".to_owned(),
    }];
    assert_eq!(layer_problems(&[model], Some(&same)), Vec::<String>::new());
}

#[test]
fn a_description_holds_up_to_its_limit_and_no_more() {
    let long = |count: usize| GOOD.replace("Tickets des OPAC je Tag", &"x".repeat(count));
    assert!(parse("m.yaml", &long(MAX_DESCRIPTION)).is_ok());
    assert!(refused(&long(MAX_DESCRIPTION + 1)).contains(&format!("at most {MAX_DESCRIPTION} characters")));
}

#[test]
fn a_field_holds_up_to_the_synonym_limit_and_no_more() {
    let list = |count: usize| {
        (0..count)
            .map(|index| format!("s{index}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let with = |count| GOOD.replace("synonyms: [Status]", &format!("synonyms: [{}]", list(count)));
    let model = parse("m.yaml", &with(MAX_SYNONYMS)).expect("at the limit");
    assert_eq!(model.dimensions["state"].synonyms.len(), MAX_SYNONYMS);
    assert!(refused(&with(MAX_SYNONYMS + 1)).contains(&format!("at most {MAX_SYNONYMS}")));
}

#[test]
fn a_layer_holds_up_to_the_model_limit_and_no_more() {
    let model = parse("m.yaml", GOOD).expect("valid");
    let models = |count: usize| {
        (0..count)
            .map(|index| {
                let mut each = model.clone();
                each.name = format!("m{index}");
                each.table = format!("t{index}");
                each
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(layer_problems(&models(MAX_MODELS), None), Vec::<String>::new());
    assert_eq!(
        layer_problems(&models(MAX_MODELS + 1), None),
        [format!("at most {MAX_MODELS} models")]
    );
}
