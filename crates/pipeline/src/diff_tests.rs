//! The diff of two versions (#421, PIPE-10): header first, then removed
//! nodes in the old order, then the nodes of the new version in file order,
//! one change per differing field in a fixed order.

use super::sample::sample;
use super::*;

/// One expected change: node (`None` for the header), what, field, from, to.
type Row = (
    Option<&'static str>,
    What,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
);

const SQL_B: &str = "SELECT doc\nFROM {bronze_a}";
const SQL_B2: &str = "SELECT doc, 1 AS one\nFROM {bronze_a}";
const CODE_B: &str = "rows = list(bronze_a)\nreturn rows";

fn expected(rows: &[Row]) -> Vec<Change> {
    rows.iter()
        .map(|&(node, what, field, from, to)| Change {
            node: node.map(str::to_owned),
            what,
            field: field.to_owned(),
            from: from.map(str::to_owned),
            to: to.map(str::to_owned),
        })
        .collect()
}

fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| (*item).to_owned()).collect()
}

fn source(name: &str, api: &str, services: &[&str]) -> Node {
    Node {
        name: name.to_owned(),
        doc: "Raw.".to_owned(),
        inputs: Vec::new(),
        kind: Kind::Source {
            api: api.to_owned(),
            services: strings(services),
        },
    }
}

fn sql(name: &str, layer: Layer, inputs: &[&str], query: &str) -> Node {
    Node {
        name: name.to_owned(),
        doc: "Rows.".to_owned(),
        inputs: strings(inputs),
        kind: Kind::Sql {
            layer,
            sql: query.to_owned(),
        },
    }
}

fn python(name: &str, layer: Layer, inputs: &[&str], code: &str) -> Node {
    Node {
        name: name.to_owned(),
        doc: "Rows.".to_owned(),
        inputs: strings(inputs),
        kind: Kind::Python {
            layer,
            code: code.to_owned(),
        },
    }
}

/// A pipeline: header, one source, one silver SQL node.
fn base() -> Spec {
    Spec {
        format: FORMAT.to_owned(),
        key: "demo".to_owned(),
        title: "Demo".to_owned(),
        schedule: Some("@daily".to_owned()),
        doc: "Demo.".to_owned(),
        nodes: vec![
            source("bronze_a", "/api/a", &["component:default/a"]),
            sql("silver_b", Layer::Silver, &["bronze_a"], SQL_B),
        ],
    }
}

#[test]
fn equal_specs_have_no_changes() {
    assert_eq!(diff(&base(), &base()), Vec::new());
}

const HEADER: &[Row] = &[
    (None, What::Changed, "title", Some("Demo"), Some("Neu")),
    (None, What::Changed, "schedule", Some("@daily"), None),
    (None, What::Changed, "doc", Some("Demo."), Some("Other.")),
    (Some("silver_b"), What::Changed, "doc", Some("Rows."), Some("Changed.")),
];

#[test]
fn header_changes_come_first_in_the_order_title_schedule_doc() {
    let mut to = base();
    to.nodes[1].doc = "Changed.".to_owned();
    to.doc = "Other.".to_owned();
    to.schedule = None;
    to.title = "Neu".to_owned();
    assert_eq!(diff(&base(), &to), expected(HEADER));
}

const SCHEDULE_ADDED: &[Row] = &[(None, What::Changed, "schedule", None, Some("@weekly"))];

#[test]
fn a_missing_schedule_is_none_on_its_side() {
    let mut from = base();
    from.schedule = None;
    let mut to = base();
    to.schedule = Some("@weekly".to_owned());
    assert_eq!(diff(&from, &to), expected(SCHEDULE_ADDED));
}

const MOVED: &[Row] = &[
    (Some("silver_c"), What::Removed, "node", Some("sql"), None),
    (Some("gold_e"), What::Removed, "node", Some("python"), None),
    (Some("silver_d"), What::Added, "node", None, Some("python")),
    (Some("silver_b"), What::Changed, "sql", Some(SQL_B), Some(SQL_B2)),
    (Some("bronze_f"), What::Added, "node", None, Some("source")),
];

/// Removed nodes in the order of `from`, then the nodes of `to` in file
/// order; an unchanged node gives nothing, wherever it moved.
#[test]
fn removed_nodes_come_first_then_the_new_file_order() {
    let mut from = base();
    from.nodes.push(sql("silver_c", Layer::Silver, &["bronze_a"], SQL_B));
    from.nodes.push(python("gold_e", Layer::Gold, &["silver_b"], CODE_B));
    let mut to = base();
    let unchanged = to.nodes.remove(0);
    to.nodes[0] = sql("silver_b", Layer::Silver, &["bronze_a"], SQL_B2);
    to.nodes
        .insert(0, python("silver_d", Layer::Silver, &["bronze_a"], CODE_B));
    to.nodes.push(source("bronze_f", "/api/f", &["component:default/f"]));
    to.nodes.push(unchanged);
    assert_eq!(diff(&from, &to), expected(MOVED));
}

const RENAMED: &[Row] = &[
    (Some("silver_b"), What::Removed, "node", Some("sql"), None),
    (Some("silver_renamed"), What::Added, "node", None, Some("sql")),
];

#[test]
fn nodes_are_matched_by_name_so_a_rename_is_removed_and_added() {
    let mut to = base();
    to.nodes[1].name = "silver_renamed".to_owned();
    assert_eq!(diff(&base(), &to), expected(RENAMED));
}

const SQL_FIELDS: &[Row] = &[
    (Some("silver_b"), What::Changed, "doc", Some("Rows."), Some("")),
    (
        Some("silver_b"),
        What::Changed,
        "inputs",
        Some("bronze_a"),
        Some("bronze_a, bronze_z"),
    ),
    (Some("silver_b"), What::Changed, "layer", Some("silver"), Some("gold")),
    (Some("silver_b"), What::Changed, "sql", Some(SQL_B), Some(SQL_B2)),
];

/// Fields in the order doc, inputs, kind, layer, api, services, sql, code;
/// inputs joined with ", ", the layer by its name.
#[test]
fn a_changed_node_lists_its_fields_in_a_fixed_order() {
    let mut to = base();
    to.nodes[1] = sql("silver_b", Layer::Gold, &["bronze_a", "bronze_z"], SQL_B2);
    to.nodes[1].doc = String::new();
    assert_eq!(diff(&base(), &to), expected(SQL_FIELDS));
}

const SOURCE_FIELDS: &[Row] = &[
    (Some("bronze_a"), What::Changed, "api", Some("/api/a"), Some("/api/b")),
    (
        Some("bronze_a"),
        What::Changed,
        "services",
        Some("component:default/a"),
        Some("component:default/a, component:default/b"),
    ),
];

#[test]
fn source_fields_are_api_and_services_joined() {
    let mut to = base();
    to.nodes[0] = source("bronze_a", "/api/b", &["component:default/a", "component:default/b"]);
    assert_eq!(diff(&base(), &to), expected(SOURCE_FIELDS));
}

const SQL_TO_PYTHON: &[Row] = &[
    (Some("silver_b"), What::Changed, "kind", Some("sql"), Some("python")),
    (Some("silver_b"), What::Changed, "sql", Some(SQL_B), None),
    (Some("silver_b"), What::Changed, "code", None, Some(CODE_B)),
];

/// A field the other kind lacks is `None` on that side; the layer stays.
#[test]
fn a_new_kind_gives_the_kind_and_the_fields_each_side_lacks() {
    let mut to = base();
    to.nodes[1] = python("silver_b", Layer::Silver, &["bronze_a"], CODE_B);
    assert_eq!(diff(&base(), &to), expected(SQL_TO_PYTHON));
}

const SOURCE_TO_SQL: &[Row] = &[
    (Some("bronze_a"), What::Changed, "doc", Some("Raw."), Some("Rows.")),
    (Some("bronze_a"), What::Changed, "inputs", Some(""), Some("bronze_z")),
    (Some("bronze_a"), What::Changed, "kind", Some("source"), Some("sql")),
    (Some("bronze_a"), What::Changed, "layer", Some("bronze"), Some("silver")),
    (Some("bronze_a"), What::Changed, "api", Some("/api/a"), None),
    (
        Some("bronze_a"),
        What::Changed,
        "services",
        Some("component:default/a"),
        None,
    ),
    (Some("bronze_a"), What::Changed, "sql", None, Some(SQL_B)),
];

/// A source has the layer bronze; its inputs are empty, joined as "".
#[test]
fn a_source_turned_into_sql_lists_every_field_in_order() {
    let mut to = base();
    to.nodes[0] = sql("bronze_a", Layer::Silver, &["bronze_z"], SQL_B);
    assert_eq!(diff(&base(), &to), expected(SOURCE_TO_SQL));
}

const PYTHON_CODE: &[Row] = &[(Some("gold_e"), What::Changed, "code", Some(CODE_B), Some("return []"))];

#[test]
fn changed_python_code_is_one_change() {
    let mut from = base();
    from.nodes.push(python("gold_e", Layer::Gold, &["silver_b"], CODE_B));
    let mut to = from.clone();
    to.nodes[2] = python("gold_e", Layer::Gold, &["silver_b"], "return []");
    assert_eq!(diff(&from, &to), expected(PYTHON_CODE));
}

#[test]
fn a_change_serializes_with_lowercase_what_and_null_for_missing() {
    let change = &expected(SCHEDULE_ADDED)[0];
    assert_eq!(
        serde_json::to_value(change).unwrap(),
        serde_json::json!({ "node": null, "what": "changed", "field": "schedule", "from": null, "to": "@weekly" })
    );
    let added = &expected(RENAMED)[1];
    assert_eq!(serde_json::to_value(added).unwrap()["what"], "added");
    assert_eq!(serde_json::to_value(What::Removed).unwrap(), "removed");
}

/// One small edit of `spec` per variant, each one a field the diff reads.
fn edited(spec: &Spec, variant: u64) -> Spec {
    let mut out = spec.clone();
    let last = out.nodes.len() - 1;
    match variant % 5 {
        0 => out.title.push('!'),
        1 => out.doc.push_str(" More."),
        2 => out.nodes[last].doc.push_str(" More."),
        3 => {
            out.nodes.remove(last);
        }
        _ => out
            .nodes
            .push(source("bronze_zz_new", "/api/new", &["component:default/new"])),
    }
    out
}

/// Over random valid pipelines: a spec never differs from itself, and two
/// specs have no change exactly when they are equal.
#[test]
fn the_diff_is_empty_exactly_for_equal_specs() {
    for seed in 0..200 {
        let a = sample(seed);
        assert_eq!(diff(&a, &a), Vec::new(), "seed {seed}");
        assert_eq!(diff(&a, &a.clone()), Vec::new(), "seed {seed}: a clone");
        for b in [sample(seed + 1), sample(seed + 200), edited(&a, seed)] {
            assert_eq!(diff(&a, &b).is_empty(), a == b, "seed {seed}");
            assert_eq!(diff(&b, &a).is_empty(), a == b, "seed {seed}: reversed");
        }
    }
}

/// Every added node of one direction is a removed node of the other.
#[test]
fn reversing_the_diff_swaps_added_and_removed() {
    for seed in 0..200 {
        let (a, b) = (sample(seed), edited(&sample(seed), seed));
        let count = |changes: &[Change], what: What| changes.iter().filter(|change| change.what == what).count();
        let (forward, backward) = (diff(&a, &b), diff(&b, &a));
        assert_eq!(
            count(&forward, What::Added),
            count(&backward, What::Removed),
            "seed {seed}"
        );
        assert_eq!(
            count(&forward, What::Removed),
            count(&backward, What::Added),
            "seed {seed}"
        );
        assert_eq!(forward.len(), backward.len(), "seed {seed}");
    }
}
