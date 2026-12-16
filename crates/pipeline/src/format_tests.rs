//! Tests of the pipeline format (#420): round trip, refusals with their
//! line, computed classes, limits, and that nothing is ever run.

use std::collections::BTreeMap;

use ulb_core::InformationClass;

use super::sample::{Rng, sample};
use super::*;

/// Seeds of the property tests; CI checks the same samples with `ruff format`.
const SEEDS: u64 = 600;

fn curated() -> Vec<(String, String)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bi/pipelines");
    let mut files: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "py"))
        .map(|path| (path.display().to_string(), std::fs::read_to_string(&path).unwrap()))
        .collect();
    files.sort();
    files
}

// req: PIPE-02.1, PIPE-04.1, PIPE-07.1
#[test]
fn writing_then_parsing_gives_every_sample_back() {
    for seed in 0..SEEDS {
        let spec = sample(seed);
        assert_eq!(validate(&spec), Ok(()), "seed {seed}");
        let text = write(&spec);
        assert_eq!(parse(&text), Ok(spec.clone()), "seed {seed}:\n{text}");
        let json = serde_json::to_string(&spec).unwrap();
        assert_eq!(serde_json::from_str::<Spec>(&json).unwrap(), spec, "seed {seed}");
    }
}

// req: PIPE-07.1
#[test]
fn every_curated_pipeline_is_canonical_and_valid() {
    let files = curated();
    assert!(!files.is_empty(), "bi/pipelines holds the demo pipeline");
    for (path, text) in files {
        let spec = parse(&text).unwrap_or_else(|problems| panic!("{path}: {problems:?}"));
        assert_eq!(write(&spec), text, "{path}");
    }
}

/// A canonical file to mutate in the refusal fixtures.
const BASE: &str = r#""""Demo."""

from ulb_pipelines import pipeline, source, sql

pipeline(key="demo", title="Demo", schedule="@daily")


@source(api="/api/tickets", services=["component:default/opac"])
def bronze_tickets():
    """Raw."""


@sql(layer="silver")
def silver_tickets(bronze_tickets):
    return """
        SELECT doc
        FROM {bronze_tickets}
        """
"#;

fn refused(text: &str) -> Vec<Problem> {
    parse(text).expect_err(text)
}

fn assert_refusals(cases: &[(&str, &str, usize, &str)]) {
    for (from, to, line, reason) in cases {
        assert!(BASE.contains(from), "fixture `{from}` is not in the base");
        let problems = refused(&BASE.replacen(from, to, 1));
        assert!(
            problems
                .iter()
                .any(|problem| problem.line == *line && problem.reason.contains(reason)),
            "{from} -> {to}: expected line {line} `{reason}`, got {problems:?}"
        );
    }
}

#[test]
fn the_base_fixture_is_canonical() {
    assert_eq!(write(&parse(BASE).unwrap()), BASE);
}

/// (search, replacement in the base fixture, line, part of the reason)
const REFUSALS: &[(&str, &str, usize, &str)] = &[
    ("\"\"\"Demo.\"\"\"", "x = 1", 1, "starts with its docstring"),
    (
        "from ulb_pipelines import pipeline, source, sql",
        "import os",
        3,
        "expected `from ulb_pipelines import",
    ),
    (
        "pipeline, source, sql",
        "pipeline, source, sql, os",
        3,
        "`os` is not a name",
    ),
    ("pipeline, source, sql", "source, sql", 3, "import `pipeline`"),
    ("pipeline, source, sql", "pipeline, source", 13, "import `sql`"),
    (
        "schedule=\"@daily\")",
        "schedule=\"@daily\", owner=\"x\")",
        5,
        "takes no argument `owner`",
    ),
    (
        "schedule=\"@daily\")",
        "schedule=\"@daily\", key=\"x\")",
        5,
        "given twice",
    ),
    ("title=\"Demo\", ", "", 5, "argument `title` is missing"),
    ("key=\"demo\"", "key=[\"demo\"]", 5, "`key` is a string"),
    ("schedule=\"@daily\"", "schedule=\"@monthly\"", 0, "schedule `@monthly`"),
    (
        "schedule=\"@daily\"",
        "schedule=[\"x\"]",
        5,
        "`schedule` is a string or None",
    ),
    ("key=\"demo\"", "key=f\"demo\"", 5, "string prefix `f`"),
    (
        "key=\"demo\"",
        "key=\"demo # x\"  # comment",
        5,
        "comments are allowed only",
    ),
    ("key=\"demo\"", "key=1", 5, "unexpected `1`"),
    ("key=\"demo\"", "key=\"de\\qmo\"", 5, "only the escapes"),
    ("key=\"demo\"", "key=\"demo\n\"", 5, "string not closed"),
    ("key=\"demo\"", "key=\"\"\"demo\"\"\"", 5, "triple-quoted strings"),
    ("pipeline(key=", "run(key=", 5, "expected `pipeline(...)`"),
    ("@source(api", "@load(api", 8, "`@load` is no decorator"),
    ("@source(api", "source(api", 8, "expected a decorated node function"),
    ("def bronze_tickets():", "x = 1", 9, "expected `def` right after"),
    ("def bronze_tickets():", "def bronze_tickets(,):", 9, "expected a name"),
    (
        "services=[\"component:default/opac\"]",
        "services=\"x\"",
        8,
        "`services` is a list of strings",
    ),
    (
        "services=[\"component:default/opac\"]",
        "services=[None]",
        8,
        "a list holds only strings",
    ),
    (
        "services=[\"component:default/opac\"]",
        "services=[\"a\" \"b\"]",
        8,
        "expected `,` or `]`",
    ),
    ("api=\"/api/tickets\", ", "", 8, "argument `api` is missing"),
    ("\"\"\"Raw.\"\"\"", "\"\"\"Raw.", 10, "docstring not closed"),
    ("\"\"\"Raw.\"\"\"", "\"\"\"\"Raw.\"\"\"", 10, "start or end with `\"`"),
    ("\"\"\"Raw.\"\"\"", "return 1", 10, "holds only its docstring"),
    (
        "@sql(layer=\"silver\")",
        "@sql(layer=\"platinum\")",
        13,
        "`platinum` is no layer",
    ),
    (
        "    return \"\"\"\n",
        "    return \"\"\"SELECT\n",
        15,
        "returns one `\"\"\"` string",
    ),
    (
        "        FROM {bronze_tickets}",
        "        FROM {bronze_tickets} \\\\",
        15,
        "may not hold",
    ),
    ("        SELECT doc", "  SELECT doc", 16, "indent this line by 4 spaces"),
    ("\npipeline(key=", "\n  pipeline(key=", 5, "unexpected indentation"),
    (
        "@sql(layer=\"silver\")",
        "@sql(layer=(\"silver\"",
        13,
        "brackets not closed",
    ),
    (
        "pipeline(key=\"demo\", title=\"Demo\", schedule=\"@daily\")",
        "pipeline(key=\"demo\", title=\"Demo\", schedule=\"@daily\") x",
        5,
        "unexpected text",
    ),
    (
        "def bronze_tickets():\n    \"\"\"Raw.\"\"\"",
        "def bronze_tickets(): ...\n    \"\"\"Raw.\"\"\"",
        10,
        "nothing may follow",
    ),
    (
        "def silver_tickets(bronze_tickets):\n    return \"\"\"\n        SELECT doc\n        FROM {bronze_tickets}\n        \"\"\"\n",
        "def silver_tickets(bronze_tickets): ...\n",
        13,
        "returns one",
    ),
    ("\"\"\"Demo.\"\"\"", "\"\"\"Demo\\.\"\"\"", 1, "may not hold"),
    ("Demo.", "Demo\t.", 0, "tabs"),
];

// req: PIPE-03.1
#[test]
fn every_refusal_names_its_line_and_reason() {
    assert_refusals(REFUSALS);
}

/// (search, replacement in the base fixture, line, part of the reason)
const RULES: &[(&str, &str, usize, &str)] = &[
    ("key=\"demo\"", "key=\"Demo\"", 0, "key `Demo`"),
    ("title=\"Demo\"", "title=\"\"", 0, "title: one line"),
    ("\"\"\"Demo.\"\"\"", "\"\"\"\"\"\"", 0, "needs a docstring"),
    (
        "def bronze_tickets()",
        "def silver_raw()",
        8,
        "the name starts with `bronze_`",
    ),
    ("api=\"/api/tickets\"", "api=\"/tickets\"", 8, "api `/tickets`"),
    (
        "services=[\"component:default/opac\"]",
        "services=[]",
        8,
        "services: at least one",
    ),
    (
        "services=[\"component:default/opac\"]",
        "services=[\"Opac\"]",
        8,
        "service `Opac`",
    ),
    (
        "def bronze_tickets()",
        "def bronze_tickets(bronze_x)",
        8,
        "a source node has no inputs",
    ),
    (
        "@sql(layer=\"silver\")",
        "@sql(layer=\"bronze\")",
        13,
        "only source nodes write bronze",
    ),
    ("        SELECT doc", "        DELETE doc", 13, "one `SELECT`"),
    ("        SELECT doc", "        SELECT doc;", 13, "no `;`"),
    ("{bronze_tickets}", "{bronze_other}", 13, "`{bronze_other}` is no input"),
    ("{bronze_tickets}", "bronze.tickets", 13, "names schema `bronze`"),
    (
        "{bronze_tickets}",
        "{bronze_tickets} JOIN gold_v2 . x",
        13,
        "names schema `gold_v2`",
    ),
    ("{bronze_tickets}", "x", 13, "input `bronze_tickets` is not used"),
    (
        "(bronze_tickets)",
        "(gold_tickets)",
        13,
        "input `gold_tickets` is no node of layer silver",
    ),
    (
        "(bronze_tickets)",
        "(bronze_tickets, bronze_tickets)",
        13,
        "named twice",
    ),
    (
        "(bronze_tickets)",
        "(bronze_tickets, silver_tickets)",
        13,
        "does not read itself",
    ),
    ("def bronze_tickets()", "def silver_tickets()", 13, "defined twice"),
];

#[test]
fn every_rule_of_validate_refuses_with_the_node_line() {
    assert_refusals(RULES);
}

fn spec_with(nodes: Vec<Node>) -> Spec {
    let mut spec = parse(BASE).unwrap();
    spec.nodes = nodes;
    spec
}

fn sql_node(name: &str, layer: Layer, inputs: &[&str]) -> Node {
    let sql = format!(
        "SELECT 1\nFROM {}",
        inputs
            .iter()
            .map(|input| format!("{{{input}}}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
    Node {
        name: name.to_owned(),
        doc: String::new(),
        inputs: inputs.iter().map(|input| (*input).to_owned()).collect(),
        kind: Kind::Sql { layer, sql },
    }
}

fn source_node(name: &str, services: &[&str]) -> Node {
    Node {
        name: name.to_owned(),
        doc: String::new(),
        inputs: Vec::new(),
        kind: Kind::Source {
            api: "/api/x".to_owned(),
            services: services.iter().map(|service| (*service).to_owned()).collect(),
        },
    }
}

fn reasons(spec: &Spec) -> Vec<String> {
    validate(spec)
        .unwrap_err()
        .into_iter()
        .map(|problem| problem.reason)
        .collect()
}

fn has(reasons: &[String], part: &str) -> bool {
    reasons.iter().any(|reason| reason.contains(part))
}

#[test]
fn spec_rules_hold_for_specs_from_the_editor_too() {
    let cyclic = spec_with(vec![
        source_node("bronze_a", &["s"]),
        sql_node("silver_b", Layer::Silver, &["silver_c", "bronze_a"]),
        sql_node("silver_c", Layer::Silver, &["silver_b"]),
    ]);
    assert!(has(&reasons(&cyclic), "through a cycle"));
    let mut wrong = spec_with(vec![source_node("bronze_a", &["s"])]);
    wrong.format = "other/1".to_owned();
    wrong.doc = " padded".to_owned();
    wrong.nodes[0].doc = "a\"".to_owned();
    let found = reasons(&wrong);
    assert!(has(&found, "format is `ulb-pipeline/1`"), "{found:?}");
    assert!(has(&found, "no surrounding or trailing spaces"), "{found:?}");
    assert!(has(&found, "node `bronze_a`: a docstring may not"), "{found:?}");
    assert_eq!(Problem::at(0, "whole").to_string(), "whole");
    assert_eq!(Problem::at(3, "here").to_string(), "line 3: here");
}

#[test]
fn python_code_from_the_editor_must_write_back_unchanged() {
    let mut python = spec_with(vec![source_node("bronze_a", &["s"])]);
    python.nodes.push(Node {
        name: "silver_p".to_owned(),
        doc: String::new(),
        inputs: vec!["bronze_a".to_owned()],
        kind: Kind::Python {
            layer: Layer::Silver,
            code: "\n\"\"\"x\"\"\"\n  \n".to_owned(),
        },
    });
    assert_eq!(reasons(&python).len(), 2, "{:?}", reasons(&python));
    python.nodes[1].kind = Kind::Python {
        layer: Layer::Silver,
        code: " ".to_owned(),
    };
    assert!(has(&reasons(&python), "needs code"));
}

#[test]
fn sql_from_the_editor_must_write_back_unchanged() {
    let mut sql = spec_with(vec![
        source_node("bronze_a", &["s"]),
        sql_node("silver_b", Layer::Silver, &["bronze_a"]),
    ]);
    sql.nodes[1].kind = Kind::Sql {
        layer: Layer::Silver,
        sql: "  SELECT 1 FROM {bronze_a}".to_owned(),
    };
    assert!(has(&reasons(&sql), "dedented"));
    sql.nodes[1].kind = Kind::Sql {
        layer: Layer::Silver,
        sql: "SELECT 1\n  \nFROM {bronze_a}".to_owned(),
    };
    assert!(has(&reasons(&sql), "lines of only spaces"));
}

#[test]
fn a_python_node_keeps_its_code_and_needs_some() {
    let text = BASE.replace("source, sql", "python, source, sql")
        + "\n\n@python(layer=\"gold\")\ndef gold_rows(silver_tickets):\n    \"\"\"Rows.\"\"\"\n    rows = list(silver_tickets)\n\n    return rows\n";
    let spec = parse(&text).unwrap();
    assert_eq!(
        spec.nodes[2].kind,
        Kind::Python {
            layer: Layer::Gold,
            code: "rows = list(silver_tickets)\n\nreturn rows".to_owned()
        }
    );
    assert_eq!(write(&spec), text);
    let empty = BASE.replace("source, sql", "python, source, sql")
        + "\n\n@python(layer=\"gold\")\ndef gold_rows(silver_tickets):\n    \"\"\"Rows.\"\"\"\n";
    assert!(refused(&empty)[0].reason.contains("needs code"));
    let no_body = BASE.replace("source, sql", "python, source, sql")
        + "\n\n@python(layer=\"gold\")\ndef gold_rows(silver_tickets):\n";
    assert!(refused(&no_body)[0].reason.contains("needs a body"));
}

#[test]
fn files_beyond_the_limits_are_refused_without_reading_them() {
    let big = format!("{BASE}#{}\n", "x".repeat(MAX_BYTES));
    assert!(refused(&big)[0].reason.contains("larger than"));
    assert!(
        refused(&BASE.replace('\n', "\r\n"))[0]
            .reason
            .contains("carriage returns")
    );
    let mut many = parse(BASE).unwrap();
    many.nodes = (0..=MAX_NODES)
        .map(|index| source_node(&format!("bronze_n{index}"), &["s"]))
        .collect();
    let problems = refused(&write(&many));
    assert!(
        problems.iter().any(|problem| problem.reason.contains("1 to 200 nodes")),
        "{problems:?}"
    );
}

#[test]
fn an_empty_source_body_is_ellipsis_on_the_def_line() {
    let text = BASE.replace(
        "def bronze_tickets():\n    \"\"\"Raw.\"\"\"",
        "def bronze_tickets(): ...",
    );
    let spec = parse(&text).unwrap();
    assert_eq!(spec.nodes[0].doc, "");
    assert_eq!(write(&spec), text);
    let in_body = BASE.replace("    \"\"\"Raw.\"\"\"", "    ...");
    assert_eq!(write(&parse(&in_body).unwrap()), text);
}

#[test]
fn layer_names_and_tables() {
    assert_eq!(Layer::of_name("silver_items"), Some(Layer::Silver));
    assert_eq!(Layer::of_name("silver_"), None);
    assert_eq!(Layer::of_name("items"), None);
    assert_eq!(Layer::named("gold"), Some(Layer::Gold));
    assert!(Layer::Bronze < Layer::Silver && Layer::Silver < Layer::Gold);
    assert_eq!(sql_node("gold_per_day", Layer::Gold, &["silver_a"]).table(), "per_day");
    assert_eq!(write::quote("it's \"x\" \"y\""), "'it\\'s \"x\" \"y\"'");
    assert_eq!(write::quote("a\\b\n\t"), "\"a\\\\b\\n\\t\"");
}

/// The class of a service in the class tests: from its name's last digit.
fn class_of(service: &str) -> Option<InformationClass> {
    match service.chars().last()? {
        '1' => Some(InformationClass::V1),
        '2' => Some(InformationClass::V2),
        '3' => Some(InformationClass::V3),
        '4' => Some(InformationClass::V4),
        _ => None,
    }
}

// req: PIPE-09.1
#[test]
fn a_gold_table_is_never_below_the_class_of_a_source_upstream() {
    let mut rng = Rng::new(7);
    for seed in 0..SEEDS {
        let mut spec = sample(seed);
        let local: Vec<String> = spec.nodes.iter().map(|node| node.name.clone()).collect();
        let mut extra = Vec::new();
        for node in &mut spec.nodes {
            if let Kind::Source { services, .. } = &mut node.kind {
                for service in services.iter_mut() {
                    service.push(char::from(b'1' + u8::try_from(rng.below(3)).unwrap()));
                }
            }
            for input in node.inputs.iter().filter(|input| !local.contains(input)) {
                extra.push(source_like(input, rng.below(3)));
            }
        }
        let mut external = spec_with(Vec::new());
        external.key = "external".to_owned();
        external.nodes = extra;
        external.nodes.sort_by(|a, b| a.name.cmp(&b.name));
        external.nodes.dedup_by(|a, b| a.name == b.name);
        let specs = [spec, external];
        let lineages = classes(&specs, class_of).unwrap_or_else(|problems| panic!("seed {seed}: {problems:?}"));
        for table in gold_tables(&specs, class_of).unwrap() {
            assert_eq!(table.schema, schema(table.class), "seed {seed}");
            let highest = table.sources.iter().filter_map(|service| class_of(service)).max();
            assert_eq!(Some(table.class), highest, "seed {seed}: {table:?}");
        }
        check_monotone(&specs, &lineages, seed);
    }
}

/// An external input as a silver node over one source of class `class`.
fn source_like(name: &str, class: usize) -> Node {
    let mut node = source_node(name, &[]);
    node.kind = Kind::Source {
        api: "/api/x".to_owned(),
        services: vec![format!("component:default/ext{}", class + 1)],
    };
    node
}

fn check_monotone(specs: &[Spec], lineages: &BTreeMap<String, Lineage>, seed: u64) {
    for node in specs.iter().flat_map(|spec| &spec.nodes) {
        for input in &node.inputs {
            assert!(
                lineages[input].class <= lineages[&node.name].class,
                "seed {seed}: {input} -> {}",
                node.name
            );
            assert!(
                lineages[input].services.is_subset(&lineages[&node.name].services),
                "seed {seed}"
            );
        }
    }
}

#[test]
fn the_demo_gold_table_is_in_the_schema_of_its_class() {
    let demo = parse(&curated()[0].1).unwrap();
    let opac = |service: &str| (service == "component:default/opac").then_some(InformationClass::V2);
    let tables = gold_tables(std::slice::from_ref(&demo), opac).unwrap();
    assert_eq!(tables.len(), 1);
    assert_eq!(
        (tables[0].schema.as_str(), tables[0].table.as_str()),
        ("gold_v2", "opac_tickets_per_day")
    );
    assert_eq!(tables[0].sources, vec!["component:default/opac".to_owned()]);
    assert_eq!(tables[0].pipeline, "opac_tickets");
}

fn class_reasons(specs: &[Spec]) -> String {
    classes(specs, class_of)
        .unwrap_err()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("; ")
}

#[test]
fn classes_refuse_what_cannot_be_classed() {
    let unknown = spec_with(vec![source_node("bronze_a", &["x"])]);
    assert!(class_reasons(&[unknown]).contains("service `x` is not in the catalog"));
    let v4 = spec_with(vec![source_node("bronze_a", &["s4"])]);
    assert!(class_reasons(&[v4]).contains("class V4 is never processed"));
    let missing = spec_with(vec![sql_node("silver_b", Layer::Silver, &["bronze_gone"])]);
    assert!(class_reasons(&[missing]).contains("input `bronze_gone` is written by no pipeline"));
    let twice = spec_with(vec![source_node("bronze_a", &["s1"])]);
    assert!(class_reasons(&[twice.clone(), twice]).contains("written by two pipelines"));
    let nothing = spec_with(vec![source_node("bronze_a", &[])]);
    assert!(class_reasons(&[nothing]).contains("no catalog service upstream"));
    let a = spec_with(vec![sql_node("silver_a", Layer::Silver, &["silver_b"])]);
    let b = spec_with(vec![sql_node("silver_b", Layer::Silver, &["silver_a"])]);
    assert!(class_reasons(&[a, b]).contains("through a cycle"));
}

// req: PIPE-08.1
#[test]
fn the_pipeline_module_runs_nothing_and_reads_nothing() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path
            .file_name()
            .is_some_and(|name| name.to_string_lossy().ends_with("_tests.rs"))
        {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for banned in [
            "std::process",
            "std::fs",
            "std::net",
            "Command::new",
            "unsafe",
            "include_str",
        ] {
            assert!(!text.contains(banned), "{}: `{banned}` (P1)", path.display());
        }
    }
}
