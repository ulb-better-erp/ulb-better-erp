//! Regression tests for the findings of the review of #420, each over the
//! whole class of the finding.

use super::sample::sample;
use super::*;

/// A valid pipeline: one source and one silver SQL node.
fn base() -> Spec {
    let mut spec = sample(0);
    spec.nodes = vec![
        Node {
            name: "bronze_a".to_owned(),
            doc: String::new(),
            inputs: Vec::new(),
            kind: Kind::Source {
                api: "/api/a".to_owned(),
                services: vec!["component:default/a".to_owned()],
            },
        },
        Node {
            name: "silver_b".to_owned(),
            doc: String::new(),
            inputs: vec!["bronze_a".to_owned()],
            kind: Kind::Sql {
                layer: Layer::Silver,
                sql: "SELECT doc\nFROM {bronze_a}".to_owned(),
            },
        },
    ];
    spec
}

fn with_sql(sql: &str) -> Spec {
    let mut spec = base();
    spec.nodes[1].kind = Kind::Sql {
        layer: Layer::Silver,
        sql: sql.to_owned(),
    };
    spec
}

#[test]
fn every_way_to_name_a_schema_in_sql_is_refused() {
    let forms = [
        "{s}.t",
        "\"{s}\".t",
        "\"{s}\".\"t\"",
        "{s}\n.t",
        "{s} /* x */ .t",
        "{s} -- x\n.t",
        "{S}.t",
    ];
    for schema in ["bronze", "silver", "gold_v1", "gold_v3", "ducklake", "public"] {
        for form in forms {
            let table = form.replace("{s}", schema).replace("{S}", &schema.to_uppercase());
            let spec = with_sql(&format!("SELECT doc\nFROM {{bronze_a}}\nJOIN {table} ON true"));
            assert!(validate(&spec).is_err(), "{table} passed");
        }
    }
    for hidden in ["U&\"!0062ronze\" UESCAPE '!'", "$a$ ' $a$", "u&'x'"] {
        assert!(
            validate(&with_sql(&format!("SELECT {hidden}\nFROM {{bronze_a}}"))).is_err(),
            "{hidden} passed"
        );
    }
    for fine in ["'bronze.x'", "{bronze_a}.doc", "\"Gold count\"", "doc -- bronze.x"] {
        let spec = with_sql(&format!("SELECT {fine}\nFROM {{bronze_a}}"));
        assert_eq!(validate(&spec), Ok(()), "{fine}");
    }
    let alias = with_sql("SELECT gold_medal.x\nFROM {bronze_a} AS gold_medal");
    assert_eq!(validate(&alias), Ok(()));
}

#[test]
fn a_with_query_counts_as_one_select_however_it_is_laid_out() {
    for head in [
        "WITH x AS (SELECT 1)",
        "WITH\n    x AS (SELECT 1)",
        "with\nx AS (SELECT 1)",
        "SELECT\n    1 AS x,",
    ] {
        let sql = format!("{head}\nSELECT doc FROM {{bronze_a}}");
        assert_eq!(validate(&with_sql(&sql)), Ok(()), "{head}");
    }
    for head in ["WITHIN", "selected", "ä", "DELETE"] {
        let sql = format!("{head}\nSELECT doc FROM {{bronze_a}}");
        assert!(validate(&with_sql(&sql)).is_err(), "{head}");
    }
}

/// Every control character and line separator in every free text either
/// is refused or survives writing and reading unchanged.
#[test]
fn no_character_in_free_text_breaks_the_round_trip() {
    let specials = (0u32..32).chain([127, 0x85, 0x2028, 0x2029]).filter_map(char::from_u32);
    for ch in specials {
        let fields: [fn(&mut Spec, char); 5] = [
            |spec, ch| spec.title = format!("Tickets {ch} per day"),
            |spec, ch| spec.doc = format!("Pipeline {ch} doc."),
            |spec, ch| spec.nodes[0].doc = format!("Raw {ch} rows."),
            |spec, ch| {
                spec.nodes[1].kind = Kind::Sql {
                    layer: Layer::Silver,
                    sql: format!("SELECT '{ch}'\nFROM {{bronze_a}}"),
                }
            },
            |spec, ch| {
                spec.nodes[1].kind = Kind::Python {
                    layer: Layer::Silver,
                    code: format!("x = '{ch}'\nreturn bronze_a"),
                }
            },
        ];
        for (index, set) in fields.iter().enumerate() {
            let mut spec = base();
            set(&mut spec, ch);
            if validate(&spec).is_ok() {
                assert_eq!(parse(&write(&spec)), Ok(spec), "field {index}, U+{:04X}", u32::from(ch));
            }
        }
    }
}

#[test]
fn docstrings_keep_the_indentation_the_formatter_keeps() {
    let mut spec = base();
    spec.nodes[0].doc = "Intro:\n  a\n  b".to_owned();
    assert!(validate(&spec).is_err());
    spec.nodes[0].doc = "Intro:\n  a\nb".to_owned();
    assert_eq!(parse(&write(&spec)), Ok(spec.clone()));
    spec.doc = "Pipeline.\n\n    indented".to_owned();
    assert!(validate(&spec).is_err());
}

#[test]
fn a_title_holds_only_characters_of_one_column() {
    for title in [
        "票据每日统计",
        "Tickets 📈",
        "Cafe\u{301}",
        "soft\u{AD}hyphen",
        "zero\u{200B}width",
    ] {
        let mut spec = base();
        spec.title = title.to_owned();
        assert!(validate(&spec).is_err(), "{title}");
    }
    for title in ["Bücher – Ausleihe € „heute“", "Ελληνικά", "Кириллица", "it's \"x\""] {
        let mut spec = base();
        spec.title = title.to_owned();
        assert_eq!(validate(&spec), Ok(()), "{title}");
    }
}

/// Airflow renders a task's SQL as a Jinja template after the platform
/// has checked it: a template builds a forbidden name or a `;` out of
/// pieces and reads Airflow's own connections. So nothing opens a
/// template, wherever it stands; SQL strings and comments mean nothing to
/// the template engine.
#[test]
fn nothing_opens_a_template_wherever_it_stands() {
    let braces = [
        "{{ 1 }}",
        "{{ ('a', 0 + --1)[0] }}",
        "{{bronze_a}}",
        "{{",
        "{% set a = 1 %}",
        "{%",
        "{# a #}",
        "{#",
        "{{{bronze_a}",
    ];
    let places = [
        "SELECT doc, @\nFROM {bronze_a}",
        "SELECT doc, '@'\nFROM {bronze_a}",
        "SELECT doc -- @\nFROM {bronze_a}",
        "SELECT doc /* @ */\nFROM {bronze_a}",
        "SELECT doc AS \"@\"\nFROM {bronze_a}",
        "SELECT doc\nFROM {bronze_a} @",
        "@ SELECT doc\nFROM {bronze_a}",
    ];
    assert_eq!(validate(&base()), Ok(()));
    for place in places {
        for brace in braces {
            let sql = place.replace('@', brace);
            let problems = validate(&with_sql(&sql)).expect_err(&sql);
            assert!(
                problems.iter().any(|problem| problem.reason.contains("Airflow")),
                "{sql}: {problems:?}"
            );
        }
    }
}

/// No text of braces, quotes and comment marks panics the check, and
/// what it accepts opens no template, also once the inputs are replaced.
#[test]
fn no_mix_of_braces_quotes_and_comments_slips_through_or_panics() {
    let pieces = [
        "{",
        "}",
        "{bronze_a}",
        "'",
        "\"",
        "--",
        "/*",
        "*/",
        "\n ",
        " ",
        "a",
        "(",
        ")",
        "%",
        "#",
        "~",
        "'{}'",
    ];
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    for _ in 0..20_000 {
        let mut sql = "SELECT doc\nFROM {bronze_a} ".to_owned();
        for _ in 0..8 {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            let pick = usize::try_from(seed >> 33).unwrap_or(0) % pieces.len();
            sql.push_str(pieces[pick]);
        }
        if validate(&with_sql(&sql)).is_ok() {
            for text in [sql.clone(), sql.replace("{bronze_a}", "silver.a")] {
                assert!(!["{{", "{%", "{#"].iter().any(|mark| text.contains(mark)), "{sql}");
            }
        }
    }
}

/// Airflow names a node's table by the part after the layer: a part that
/// is no plain name (`1x`, `_x`) is refused before saving, so the factory
/// never meets a table it cannot name (#376 review).
#[test]
fn the_table_of_a_node_is_a_plain_name() {
    for (name, ok) in [
        ("bronze_a", true),
        ("bronze_a1_b", true),
        ("bronze_1x", false),
        ("bronze__x", false),
        ("bronze_", false),
    ] {
        let mut spec = base();
        spec.nodes[1].inputs = vec![name.to_owned()];
        spec.nodes[1].kind = Kind::Sql {
            layer: Layer::Silver,
            sql: format!("SELECT doc\nFROM {{{name}}}"),
        };
        spec.nodes[0].name = name.to_owned();
        let problems = validate::check(&spec);
        let named = problems.iter().any(|(_, reason)| reason.contains("the table after"));
        assert_eq!(named, !ok, "{name}: {problems:?}");
    }
}
