//! Regression tests for the function allowlist of a query (#376 review,
//! P4): every way to reach a function off the list is refused, and the
//! queries of the demo and of the samples pass.

use super::calls::forbidden;
use super::sample::sample;
use super::{Kind, Layer, Node, validate};

/// Functions that read or write files, change settings or run other SQL.
const DANGEROUS: [&str; 8] = [
    "pg_read_file",
    "pg_read_binary_file",
    "lo_export",
    "lo_import",
    "set_config",
    "query_to_xml",
    "read_csv",
    "dblink",
];

/// The ways to write a call of `{f}`.
const FORMS: [&str; 9] = [
    "{f}('/etc/passwd')",
    "{F}('/etc/passwd')",
    "\"{f}\"('/etc/passwd')",
    "pg_catalog.{f}('/etc/passwd')",
    "{f} ('/etc/passwd')",
    "{f}\n('/etc/passwd')",
    "{f} /* x */ ('/etc/passwd')",
    "{f} -- x\n('/etc/passwd')",
    "count(*) FILTER (WHERE {f}('x') IS NULL)",
];

#[test]
fn every_way_to_call_a_function_off_the_list_is_refused() {
    for function in DANGEROUS {
        for form in FORMS {
            let call = form.replace("{f}", function).replace("{F}", &function.to_uppercase());
            let sql = format!("SELECT {call}\nFROM {{bronze_a}}");
            assert!(forbidden(&sql).is_some(), "{sql} passed");
        }
    }
}

#[test]
fn a_string_or_a_broken_placeholder_before_a_bracket_is_refused() {
    for sql in [
        "SELECT U&\"!0070g_read_file\" UESCAPE '!'('x')",
        "SELECT { pg_read_file('x') }",
        "SELECT 'x'('y')",
        "SELECT {a}('x')",
    ] {
        assert!(forbidden(sql).is_some(), "{sql} passed");
    }
}

#[test]
fn every_keyword_that_writes_is_refused() {
    for sql in [
        "WITH x AS (DELETE FROM {a} RETURNING *) SELECT * FROM x",
        "WITH x AS (INSERT INTO t VALUES (1) RETURNING *) SELECT 1",
        "SELECT * INTO t FROM {a}",
        "SELECT * FROM {a} FOR UPDATE",
        "SELECT * FROM {a} FOR SHARE",
        "WITH x AS (update t SET a = 1 RETURNING *) SELECT 1",
    ] {
        assert!(forbidden(sql).is_some(), "{sql} passed");
    }
}

#[test]
fn names_in_strings_comments_quotes_and_placeholders_pass() {
    for sql in [
        "SELECT 'pg_read_file(x)' AS a\nFROM {a}",
        "SELECT a -- pg_read_file(x), delete\nFROM {a}",
        "SELECT a /* set_config(x) into */\nFROM {a}",
        "SELECT \"update\", \"delete\" FROM {a}",
        "SELECT a FROM {a} WHERE b IN ('x', 'y')",
        "SELECT a FROM {a}\n/**/WHERE b IN (1)",
        "SELECT a FROM {into} JOIN {set_a} ON true",
    ] {
        assert_eq!(forbidden(sql), None, "{sql}");
    }
}

#[test]
fn ordinary_queries_pass() {
    for sql in [
        "SELECT day, state, count(*) AS ticket_count\nFROM {silver_tickets}\nGROUP BY day, state",
        "SELECT (doc->>'created')::date AS day, coalesce(doc->>'state', 'open')\nFROM {bronze_a}",
        "WITH x AS MATERIALIZED (SELECT a FROM {a}) SELECT * FROM x WHERE EXISTS (SELECT 1)",
        "SELECT row_number() OVER (PARTITION BY a ORDER BY b), CAST(c AS numeric(10, 2))\nFROM {a}",
        "SELECT percentile_cont(0.5) WITHIN GROUP (ORDER BY a)\nFROM {a}\nGROUP BY ROLLUP (b)",
        "SELECT extract(year FROM d), substring(s FROM 1 FOR 2)\nFROM (SELECT * FROM {a}) AS t\nJOIN {b} ON (t.a = b.a)",
        "SELECT a FROM {a} UNION (SELECT a FROM {b}) LIMIT (10) OFFSET (5)",
    ] {
        assert_eq!(forbidden(sql), None, "{sql}");
    }
}

/// Calls that hide behind a nested comment, a field selection or a name of
/// the server's catalog (#376 review, round 2).
#[test]
fn hidden_calls_and_catalog_reads_are_refused() {
    for sql in [
        "SELECT a /* /* */ ' */ , lo_export(1, '/tmp/x') AS x -- '\nFROM {a}",
        "SELECT a /* /* /* */ */ ' */ , lo_export(1, '/tmp/x') -- '\nFROM {a}",
        "SELECT a /* /* */ ' */ FROM {a} FOR UPDATE -- '",
        "SELECT ('/etc/hostname'::text).lo_export",
        "SELECT (ARRAY['/etc/hostname'])[1].lo_export",
        "SELECT ('/etc/hostname'::text) . \"lo_export\"",
        "SELECT 'x'.lo_export",
        "SELECT setting FROM pg_settings",
        "SELECT * FROM \"pg_stat_activity\"",
        "SELECT * FROM information_schema.tables",
    ] {
        assert!(forbidden(sql).is_some(), "{sql} passed");
    }
    for sql in [
        "SELECT t.a, {a}.b, (t.c)::text\nFROM {a} AS t /* one comment */",
        "SELECT (t).*\nFROM {a} AS t",
    ] {
        assert_eq!(forbidden(sql), None, "{sql}");
    }
}

/// A nested comment also hides no schema from the whole validation: the
/// schema guard scans comments the simple way, the call guard refuses them.
#[test]
fn a_nested_comment_hides_no_schema() {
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
                sql: "SELECT doc /* /* */ ' */ , gold_v3.t.x -- '\nFROM {bronze_a}".to_owned(),
            },
        },
    ];
    assert!(validate(&spec).is_err());
    for hidden in [
        "SELECT doc\nFROM {bronze_a} /*/ ' */ JOIN bronze.t ON 'x' = ' '",
        "SELECT doc\nFROM {bronze_a} JOIN /**/bronze.t ON true",
        "SELECT doc\nFROM {bronze_a} JOIN /*/ x */ ducklake.t ON true",
    ] {
        if let Kind::Sql { sql, .. } = &mut spec.nodes[1].kind {
            *sql = hidden.to_owned();
        }
        assert!(validate(&spec).is_err(), "{hidden} passed");
    }
    if let Kind::Sql { sql, .. } = &mut spec.nodes[1].kind {
        *sql = "SELECT doc\nFROM {bronze_a}".to_owned();
    }
    assert_eq!(validate(&spec), Ok(()));
}

/// The reason names what is wrong: a table of the server's catalog is not
/// just another table outside the inputs.
#[test]
fn a_catalog_name_is_refused_as_one_in_any_spelling() {
    for (sql, name) in [
        ("SELECT setting FROM pg_settings", "pg_settings"),
        ("SELECT setting FROM PG_Settings", "pg_settings"),
        ("SELECT * FROM \"PG_Stat_Activity\"", "PG_Stat_Activity"),
        ("SELECT * FROM information_schema.tables", "information_schema"),
        ("SELECT * FROM \"Information_Schema\".tables", "Information_Schema"),
    ] {
        assert_eq!(
            forbidden(sql),
            Some(format!(
                "the query names `{name}` of the server's catalog; read tables only through inputs"
            )),
            "{sql}"
        );
    }
}

/// The factory replaces only `{name}`; other braces reach the server as
/// they stand, so they are no table of the query.
#[test]
fn braces_without_an_input_name_are_no_table() {
    for braces in ["{}", "{ a }", "{A}", "{a-b}", "{pg_read_file('x')}", "{a"] {
        let sql = format!("SELECT a FROM {braces}");
        assert!(forbidden(&sql).is_some(), "{sql} passed");
    }
    assert_eq!(forbidden("SELECT a FROM {a}"), None);
}
