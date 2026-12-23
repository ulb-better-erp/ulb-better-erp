//! Boundary tests: the exact column where the writer breaks a line, the
//! limits of every rule, the escapes and line numbers of the parser. They
//! pin what the `ruff format` sample check in CI shows only as a whole.

use super::sample::sample;
use super::*;

/// A valid pipeline: header, one source, one silver SQL node.
fn base() -> Spec {
    let mut spec = sample(0);
    spec.key = "demo".to_owned();
    spec.title = "Demo".to_owned();
    spec.schedule = Some("@daily".to_owned());
    spec.doc = "Demo.".to_owned();
    spec.nodes = vec![
        source("bronze_a", "/api/a", &["component:default/a"]),
        sql("silver_b", &["bronze_a"]),
    ];
    spec
}

fn source(name: &str, api: &str, services: &[&str]) -> Node {
    Node {
        name: name.to_owned(),
        doc: "Raw.".to_owned(),
        inputs: Vec::new(),
        kind: Kind::Source {
            api: api.to_owned(),
            services: services.iter().map(|s| (*s).to_owned()).collect(),
        },
    }
}

fn sql(name: &str, inputs: &[&str]) -> Node {
    let from = inputs
        .iter()
        .map(|input| format!("{{{input}}}"))
        .collect::<Vec<_>>()
        .join(", ");
    Node {
        name: name.to_owned(),
        doc: String::new(),
        inputs: inputs.iter().map(|input| (*input).to_owned()).collect(),
        kind: Kind::Sql {
            layer: Layer::Silver,
            sql: format!("SELECT 1\nFROM {from}"),
        },
    }
}

/// The lines of the first statement starting with `start`: one line, or
/// up to the line that closes its bracket at column 0.
fn block(text: &str, start: &str) -> Vec<String> {
    let mut lines = text.lines().skip_while(|line| !line.starts_with(start));
    let first = lines.next().unwrap_or_default().to_owned();
    if !first.ends_with('(') {
        return vec![first];
    }
    let mut block = vec![first];
    for line in lines {
        block.push(line.to_owned());
        if line.starts_with(')') {
            break;
        }
    }
    block
}

fn round_trip(spec: &Spec) -> String {
    assert_eq!(validate(spec), Ok(()));
    let text = write(spec);
    assert_eq!(parse(&text).as_ref(), Ok(spec), "{text}");
    text
}

#[test]
fn the_header_breaks_exactly_at_88_columns() {
    for n in 30..60 {
        let mut spec = base();
        // Two-byte letters: the width counts characters, not bytes.
        spec.title = "ü".repeat(n);
        let title = &spec.title;
        let lines = block(&round_trip(&spec), "pipeline(");
        let one = format!("pipeline(key=\"demo\", title=\"{title}\", schedule=\"@daily\")");
        let expected: Vec<String> = if 49 + n <= 88 {
            vec![one]
        } else if 43 + n <= 88 {
            vec![
                "pipeline(".to_owned(),
                format!("    key=\"demo\", title=\"{title}\", schedule=\"@daily\""),
                ")".to_owned(),
            ]
        } else {
            vec![
                "pipeline(".to_owned(),
                "    key=\"demo\",".to_owned(),
                format!("    title=\"{title}\","),
                "    schedule=\"@daily\",".to_owned(),
                ")".to_owned(),
            ]
        };
        assert_eq!(lines, expected, "title of {n}");
    }
}

#[test]
fn a_def_breaks_exactly_at_88_columns_and_a_lone_parameter_gets_a_comma() {
    for n in 20..40 {
        let input = format!("bronze_{}", "p".repeat(n));
        let name = format!("silver_{}", "n".repeat(40));
        let mut spec = base();
        spec.nodes = vec![
            source(&input, "/api/a", &["component:default/a"]),
            sql(&name, &[&input]),
        ];
        let lines = block(&round_trip(&spec), "def silver_");
        let one = format!("def {name}({input}):");
        if one.chars().count() <= 88 {
            assert_eq!(lines, vec![one], "{n}");
        } else {
            assert_eq!(
                lines,
                vec![format!("def {name}("), format!("    {input},"), "):".to_owned()],
                "{n}"
            );
        }
    }
}

#[test]
fn several_parameters_share_a_line_until_it_is_full() {
    for n in 30..50 {
        let a = format!("bronze_{}", "a".repeat(n));
        let b = format!("bronze_{}", "b".repeat(n));
        let mut spec = base();
        spec.nodes = vec![
            source(&a, "/api/a", &["component:default/a"]),
            source(&b, "/api/b", &["component:default/b"]),
            sql("silver_c", &[&a, &b]),
        ];
        let lines = block(&round_trip(&spec), "def silver_c");
        let inner = format!("    {a}, {b}");
        if 18 + 2 * (n + 7) <= 88 {
            assert_eq!(lines.len(), 1, "{n}");
        } else if inner.len() <= 88 {
            assert_eq!(lines, vec!["def silver_c(".to_owned(), inner, "):".to_owned()], "{n}");
        } else {
            assert_eq!(
                lines,
                vec![
                    "def silver_c(".to_owned(),
                    format!("    {a},"),
                    format!("    {b},"),
                    "):".to_owned()
                ]
            );
        }
    }
}

#[test]
fn a_list_of_several_services_goes_one_per_line_and_a_single_one_hugs() {
    let long = format!("component:default/{}", "s".repeat(60));
    let mut spec = base();
    spec.nodes = vec![source("bronze_a", "/api/a", &[&long, "component:default/b"])];
    assert_eq!(
        block(&round_trip(&spec), "@source"),
        vec![
            "@source(".to_owned(),
            "    api=\"/api/a\",".to_owned(),
            "    services=[".to_owned(),
            format!("        \"{long}\","),
            "        \"component:default/b\",".to_owned(),
            "    ],".to_owned(),
            ")".to_owned(),
        ]
    );
    let longer = format!("component:default/{}", "s".repeat(64));
    spec.nodes = vec![source("bronze_a", "/api/a", &[&longer])];
    assert_eq!(
        block(&round_trip(&spec), "@source"),
        vec![
            "@source(".to_owned(),
            "    api=\"/api/a\",".to_owned(),
            "    services=[".to_owned(),
            format!("        \"{longer}\""),
            "    ],".to_owned(),
            ")".to_owned(),
        ]
    );
    for n in [30, 31] {
        let api = format!("/api/{}", "x".repeat(n));
        spec.nodes = vec![source("bronze_a", &api, &["component:default/a", "c:d/e"])];
        let services = "services=[\"component:default/a\", \"c:d/e\"]";
        let expected = if n == 30 {
            vec![
                "@source(".to_owned(),
                format!("    api=\"{api}\", {services}"),
                ")".to_owned(),
            ]
        } else {
            vec![
                "@source(".to_owned(),
                format!("    api=\"{api}\","),
                format!("    {services},"),
                ")".to_owned(),
            ]
        };
        assert_eq!(block(&round_trip(&spec), "@source"), expected, "{n}");
    }
}

fn ok(change: impl Fn(&mut Spec)) -> bool {
    let mut spec = base();
    change(&mut spec);
    validate(&spec).is_ok()
}

fn with_source(api: &str, service: &str) -> impl Fn(&mut Spec) {
    let kind = Kind::Source {
        api: api.to_owned(),
        services: vec![service.to_owned()],
    };
    move |spec: &mut Spec| spec.nodes[0].kind = kind.clone()
}

#[test]
fn title_key_and_name_limits_hold_at_their_boundary() {
    assert!(ok(|spec| spec.title = "t".repeat(120)));
    assert!(!ok(|spec| spec.title = "t".repeat(121)));
    assert!(ok(|spec| spec.key = "k".repeat(41)));
    assert!(!ok(|spec| spec.key = "k".repeat(42)));
    assert!(!ok(|spec| spec.key = "kk".to_owned()));
    assert!(ok(|spec| spec.key = "kkk".to_owned()));
    for key in ["a-b", "ab!", "aB", "_ab", "1ab"] {
        assert!(!ok(|spec| spec.key = key.to_owned()), "{key}");
    }
}

#[test]
fn name_and_node_count_limits_hold_at_their_boundary() {
    assert!(ok(|spec| spec.nodes[0].name = format!("bronze_{}", "n".repeat(56))));
    assert!(!ok(|spec| spec.nodes[0].name = format!("bronze_{}", "n".repeat(57))));
    assert!(!ok(|spec| spec.nodes[0].name = "bronze_A".to_owned()));
    let mut many = base();
    many.nodes = (0..MAX_NODES)
        .map(|at| source(&format!("bronze_n{at}"), "/api/a", &["s"]))
        .collect();
    assert_eq!(validate(&many), Ok(()));
}

#[test]
fn api_and_service_limits_hold_at_their_boundary() {
    let api = format!("/api/{}", "a".repeat(115));
    assert!(ok(with_source(&api, "s")));
    assert!(!ok(with_source(&format!("{api}a"), "s")));
    for api in ["/api/", "/api/A", "/api/a b", "/x/a"] {
        assert!(!ok(with_source(api, "s")), "{api}");
    }
    let service = format!("c{}", "s".repeat(127));
    assert!(ok(with_source("/api/a", &service)));
    assert!(!ok(with_source("/api/a", &format!("{service}s"))));
    for service in ["1abc", "-abc", "a b", "aB", "a,b"] {
        assert!(!ok(with_source("/api/a", service)), "{service}");
    }
}

#[test]
fn every_part_of_the_text_rules_refuses_on_its_own() {
    for doc in [
        "a\"\"\"b",
        "a\\b",
        "\"a",
        "a\"",
        " a",
        "a ",
        "a \nb",
        "a\tb",
        "a\u{2028}b",
        "a\u{2029}b",
        "a\u{7}b",
    ] {
        assert!(!ok(|spec| spec.nodes[0].doc = doc.to_owned()), "{doc:?}");
    }
    for code in [
        "x = 1\t",
        "\nreturn x",
        "return x\n",
        "\"\"\"doc\"\"\"\nreturn x",
        "x = '\u{2028}'",
    ] {
        assert!(
            !ok(|spec| spec.nodes[1].kind = Kind::Python {
                layer: Layer::Silver,
                code: code.to_owned()
            }),
            "{code:?}"
        );
    }
}

fn select(sql: &str) -> impl Fn(&mut Spec) {
    let kind = Kind::Sql {
        layer: Layer::Silver,
        sql: sql.to_owned(),
    };
    move |spec: &mut Spec| spec.nodes[1].kind = kind.clone()
}

#[test]
fn schema_names_are_found_after_every_kind_of_token() {
    for fine in ["'{}'::jsonb", "'{X-1}'", "'s' || 'bronze.x'"] {
        assert!(ok(select(&format!("SELECT {fine}\nFROM {{bronze_a}}"))), "{fine}");
    }
    for alias in ["gold_v", "gold_vx"] {
        assert!(
            ok(select(&format!("SELECT {alias}.x\nFROM {{bronze_a}} AS {alias}"))),
            "{alias}"
        );
    }
    let hidden = [
        "/* c */ bronze.t",
        "'s', bronze.t",
        "-- c\nbronze.t",
        "{bronze_a}, bronze.t",
        "\"q\", bronze.t",
        "x_y, gold_v2.t",
    ];
    for hidden in hidden {
        assert!(
            !ok(select(&format!("SELECT 1\nFROM {{bronze_a}}, {hidden}"))),
            "{hidden}"
        );
    }
}

/// The base file with `from` replaced by `to`.
fn file(from: &str, to: &str) -> String {
    let text = write(&base());
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1)
}

#[test]
fn escapes_and_brackets_in_strings_are_read_exactly() {
    for title in ["a\\\\b", "a(b", "a]b", "it's", "x \\\"y\\\""] {
        let spec = parse(&file("title=\"Demo\"", &format!("title=\"{title}\""))).unwrap();
        assert_eq!(parse(&write(&spec)), Ok(spec.clone()), "{title}");
    }
    let tab = parse(&file("title=\"Demo\"", "title=\"a\\tb\"")).unwrap_err();
    assert!(tab[0].reason.starts_with("title:"), "{tab:?}");
    let newline = parse(&file("title=\"Demo\"", "title=\"a\\nb\"")).unwrap_err();
    assert!(newline[0].reason.starts_with("title:"), "{newline:?}");
}

#[test]
fn problems_name_the_line_and_token_they_are_on() {
    let colon = parse(&file("key=\"demo\"", "key:\"demo\"")).unwrap_err();
    assert_eq!((colon[0].line, colon[0].reason.as_str()), (5, "expected `=`"));
    let name = parse(&file("schedule=\"@daily\"", "schedule=Daily")).unwrap_err();
    assert_eq!(name[0].line, 5);
    assert!(name[0].reason.starts_with("a value is"));
    let bare = parse(&file("@sql(layer=\"silver\")", "@sql")).unwrap_err();
    assert_eq!((bare[0].line, bare[0].reason.as_str()), (13, "expected `(`"));
    let split = file(
        "pipeline(key=\"demo\", title=\"Demo\", ",
        "pipeline(\n    key=\"demo\",\n    title=\"Demo\",\n    ",
    );
    let deep = parse(&split.replacen("schedule=\"@daily\"", "schedule=\"@daily\",\n    owner=\"x\"", 1)).unwrap_err();
    assert_eq!(
        (deep[0].line, deep[0].reason.as_str()),
        (9, "`pipeline` takes no argument `owner`")
    );
    let cyclic = file("FROM {bronze_a}", "FROM {bronze_a}, {silver_b}").replacen(
        "def silver_b(bronze_a)",
        "def silver_b(bronze_a, silver_b)",
        1,
    );
    let problems = parse(&cyclic).unwrap_err();
    assert!(problems.iter().all(|problem| problem.line == 13), "{problems:?}");
}

#[test]
fn a_file_of_exactly_the_size_limit_is_read() {
    let mut spec = base();
    let text = write(&spec);
    spec.doc = format!("Demo.\n\n{}", "d".repeat(MAX_BYTES - text.len() - 3));
    let full = write(&spec);
    assert_eq!(full.len(), MAX_BYTES);
    assert_eq!(parse(&full), Ok(spec));
}

/// The samples behind the `ruff format` check in CI must reach every
/// form the writer has, or that check proves less than it seems.
#[test]
fn the_samples_reach_every_form_of_the_writer() {
    let specs: Vec<Spec> = (0..300).map(sample).collect();
    let texts: Vec<String> = specs.iter().map(write).collect();
    let any_text = |pattern: &str| texts.iter().any(|text| text.contains(pattern));
    for pattern in [
        "pipeline(\n    key=",
        "pipeline(key=",
        "    key=\"",
        "services=[\n",
        "(\n    bronze_",
        ",\n):",
        "(): ...",
        "\"\"\"\n\n",
        "'",
    ] {
        assert!(any_text(pattern), "no sample has {pattern:?}");
    }
    assert!(specs.iter().any(|spec| spec.schedule.is_none()));
    for schedule in SCHEDULES {
        assert!(
            specs.iter().any(|spec| spec.schedule.as_deref() == Some(schedule)),
            "{schedule}"
        );
    }
}

#[test]
fn the_samples_reach_every_kind_of_node() {
    let specs: Vec<Spec> = (0..300).map(sample).collect();
    let any_node = |test: &dyn Fn(&Node) -> bool| specs.iter().flat_map(|spec| &spec.nodes).any(test);
    assert!(any_node(&|node| matches!(
        node.kind,
        Kind::Python { layer: Layer::Gold, .. }
    )));
    assert!(any_node(&|node| matches!(
        node.kind,
        Kind::Sql {
            layer: Layer::Silver,
            ..
        }
    )));
    assert!(any_node(&|node| node
        .inputs
        .iter()
        .any(|input| input.starts_with("silver_external_"))));
    assert!(any_node(&|node| node.inputs.len() > 2));
    assert!(any_node(&|node| node.name.len() > 45));
    assert!(any_node(&|node| node.doc.contains("\n  ")));
    assert!(any_node(
        &|node| matches!(&node.kind, Kind::Source { services, .. } if services.len() > 3)
    ));
}

#[test]
fn the_samples_are_varied_and_repeatable() {
    let specs: Vec<Spec> = (0..300).map(sample).collect();
    assert!(specs.iter().any(|spec| spec.title.contains('"')) && specs.iter().any(|spec| spec.title.len() > 80));
    assert!(specs.iter().map(|spec| spec.nodes.len()).max() > Some(10));
    assert_eq!(sample(5), sample(5));
    assert_ne!(sample(5), sample(6));
}
