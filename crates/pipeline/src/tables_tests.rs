//! Regression tests for the tables of a query (#865): a name before
//! `.field` stands for whole rows everywhere, `FROM` reads only what the
//! check knows, and the text is cut into names as PostgreSQL cuts it.
//! `tests/bi_pipeline_sql.rs` asks a real PostgreSQL which queries call a
//! function this way and holds the check against its answer.

use super::calls::forbidden;

/// Things in `FROM` whose name stands for one value, with the name.
const VALUES: [(&str, &str); 12] = [
    ("unnest(ARRAY['/etc/hostname']) AS s", "s"),
    ("unnest(ARRAY['/etc/hostname']) s", "s"),
    ("unnest(ARRAY['/etc/hostname']) AS \"S\"", "\"S\""),
    ("unnest(ARRAY['/etc/hostname'])", "unnest"),
    ("LATERAL unnest(ARRAY['/etc/hostname']) AS s", "s"),
    (
        "jsonb_array_elements_text('[]') WITH ORDINALITY AS ordinality",
        "ordinality",
    ),
    ("lower('/etc/hostname') AS s", "s"),
    ("coalesce('/etc/hostname') AS s", "s"),
    ("CAST('/etc/hostname' AS text) AS s", "s"),
    ("current_user AS s", "s"),
    ("ROWS FROM (unnest(ARRAY['/etc/hostname'])) AS s", "s"),
    ("({a} CROSS JOIN unnest(ARRAY['/etc/hostname'])) AS s", "s"),
];

#[test]
fn no_field_is_read_from_the_value_of_a_function_in_from() {
    for (item, name) in VALUES {
        for sql in [
            format!("SELECT {name}.lo_import FROM {item}"),
            format!("SELECT {name}.lo_import FROM {{a}}, {item}"),
            format!("SELECT {name}.lo_import FROM {{a}} JOIN {item} ON true"),
            format!("SELECT {name}.lo_import FROM {{a}} AS t JOIN {{b}} ON t.x = 1, {item}"),
            format!("SELECT (SELECT {name}.lo_import FROM {item}) FROM {{a}}"),
            format!("SELECT 1 FROM {{a}} WHERE EXISTS (SELECT {name}.lo_import FROM {item})"),
            format!("WITH w AS (SELECT {name}.lo_import FROM {item}) SELECT 1 FROM w"),
            format!("SELECT 1 FROM {{a}} UNION SELECT {name}.lo_import FROM {item}"),
            format!("(SELECT 1 FROM {{a}}) UNION SELECT {name}.lo_import FROM {item}"),
            format!("SELECT DISTINCT FROM {item} WHERE {name}.lo_import IS NULL"),
            format!("SELECT 1 FROM {{a}} WHERE 1 IS DISTINCT FROM 2 AND EXISTS (SELECT {name}.lo_import FROM {item})"),
        ] {
            assert!(forbidden(&sql).is_some(), "{sql} passed");
        }
    }
}

/// A name declared for a table in one part of the query and for a
/// function's value in another is none to read fields from.
#[test]
fn a_name_that_anywhere_stands_for_a_value_gives_no_field() {
    for sql in [
        "SELECT q.x FROM {a} AS s, LATERAL (SELECT s.lo_import AS x FROM unnest(ARRAY['/x']) AS s) AS q",
        "SELECT q.x FROM {a} AS s, LATERAL (SELECT s.lo_import AS x FROM unnest(ARRAY['/x']) AS \"s\") AS q",
        "SELECT q.x FROM {a} AS unnest, LATERAL (SELECT unnest.lo_import AS x FROM unnest(ARRAY['/x'])) AS q",
        "SELECT q.x FROM (SELECT 1) AS s, LATERAL (SELECT s.lo_import AS x FROM unnest(ARRAY['/x']) s) AS q",
        "WITH s AS (SELECT 1) SELECT q.x FROM s, LATERAL (SELECT s.lo_import AS x FROM unnest(ARRAY['/x']) s) AS q",
        "SELECT q.x FROM {a} AS \"s\"\"t\", LATERAL (SELECT \"s\"\"t\".lo_import AS x FROM unnest(ARRAY['/x']) AS \"s\"\"t\") AS q",
    ] {
        assert!(forbidden(sql).is_some(), "{sql} passed");
    }
}

/// Spellings PostgreSQL reads as the same name, or as different names,
/// are the same and different here too.
#[test]
fn names_are_cut_as_postgresql_cuts_them() {
    let long = "a".repeat(64);
    for sql in [
        // Only ASCII letters fold: `Ä` and `ä` are two names, `"Ä"` is `Ä`.
        "SELECT Ä.lo_import FROM {a} AS ä, unnest(ARRAY['/x']) AS \"Ä\"".to_owned(),
        // A no-break space and `$` are part of a name.
        "SELECT s\u{a0}t.lo_import FROM {a} AS t, unnest(ARRAY['/x']) AS s\u{a0}t".to_owned(),
        "SELECT s$1.lo_import FROM unnest(ARRAY['/x']) AS s$1".to_owned(),
        // A doubled quote is one quote inside the name.
        "SELECT \"s\"\"t\".lo_import FROM {a} AS t, unnest(ARRAY['/x']) AS \"s\"\"t\"".to_owned(),
        // A name of 64 bytes would be cut to the 63 of another.
        format!("SELECT 1 FROM {{a}} AS {long}"),
        format!("SELECT 1 FROM {{a}} AS \"{long}\""),
        // The table's name put in place of the braces would run on.
        "SELECT 1 FROM {a}_other".to_owned(),
        "SELECT 1 FROM {a}2".to_owned(),
        "SELECT 1 FROM x{a}".to_owned(),
        "SELECT 1 FROM {a}{b}".to_owned(),
        "SELECT 1 FROM {a}\"x\"".to_owned(),
        "SELECT 1 FROM {a} AS \"{b}\"".to_owned(),
        "SELECT \"open FROM {a}".to_owned(),
    ] {
        assert!(forbidden(&sql).is_some(), "{sql} passed");
    }
    let longest = "a".repeat(63);
    for sql in [
        "SELECT ä.x, \"Ä\".x FROM {a} AS ä JOIN {b} AS Ä ON true".to_owned(),
        "SELECT \"s\"\"t\".x FROM {a} AS \"s\"\"t\"".to_owned(),
        format!("SELECT {longest}.x FROM {{a}} AS {longest}"),
        "SELECT T.x, \"t\".y FROM {a} AS t".to_owned(),
        "SELECT 1 FROM {a}/**/t JOIN {b}\nu ON true".to_owned(),
    ] {
        assert_eq!(forbidden(&sql), None, "{sql}");
    }
}

/// An input becomes `schema.table`, which PostgreSQL reads as a field of
/// something named like the schema wherever no table is expected.
#[test]
fn an_input_stands_only_in_from_or_before_a_field() {
    for sql in [
        "SELECT {bronze_lo_import} FROM unnest(ARRAY['/x']) AS bronze",
        "SELECT {a} FROM {a}",
        "SELECT count({a}) FROM {a}",
        "SELECT 1 FROM {a} WHERE {a} IS NULL",
        "SELECT 1 FROM {a} JOIN {b} ON {b}",
        "SELECT 1 FROM {a} AS t {b}",
    ] {
        assert!(forbidden(sql).is_some(), "{sql} passed");
    }
    for sql in [
        "SELECT {a}.x, {a}.* FROM {a} WHERE {a}.y = 1",
        "SELECT 1 FROM {a} JOIN {b} ON {a}.x = {b}.x",
        "SELECT tickets.day, b.x FROM {silver_tickets} JOIN {b} ON true",
    ] {
        assert_eq!(forbidden(sql), None, "{sql}");
    }
}

#[test]
fn from_reads_nothing_the_check_does_not_know() {
    for sql in [
        "SELECT 1 FROM tickets",
        "SELECT 1 FROM {a}, tickets",
        "SELECT 1 FROM {a} JOIN \"tickets\" ON true",
        "SELECT 1 FROM {a} CROSS JOIN LATERAL tickets",
        "SELECT 1 FROM current_user",
        "SELECT 1 FROM current_date",
        "WITH \"current_user\" AS (SELECT 1) SELECT 1 FROM current_user",
        "WITH w AS (SELECT 1) SELECT 1 FROM w.x",
        "WITH unnest AS (SELECT 1) SELECT 1 FROM \"unnest\"('{}')",
        "SELECT 1 FROM CAST('/x' AS text)",
        "SELECT 1 FROM trim('/x')",
        "SELECT 1 FROM ({a} CROSS JOIN coalesce('/x'))",
        "SELECT 1 FROM ROWS FROM (unnest(ARRAY[1]))",
        "SELECT 1 FROM 'x'",
        "SELECT 1 FROM {a} WHERE EXISTS (SELECT 1 FROM tickets)",
        "SELECT substring('x' FROM 1) FROM tickets",
        "SELECT 1 FROM {a} WHERE x IS DISTINCT FROM 1 UNION SELECT 1 FROM tickets",
        "SELECT 1 FROM {a} WHERE x IS NOT DISTINCT FROM 1 UNION SELECT 1 FROM tickets",
        "SELECT DISTINCT FROM tickets",
        "SELECT NOT DISTINCT FROM tickets",
        "SELECT x IS DISTINCT, 1 FROM tickets",
        // A window's name declares no WITH query.
        "SELECT 1 FROM tickets WINDOW tickets AS (PARTITION BY 1)",
        // A bracket closed too often ends nothing.
        "SELECT 1), s.lo_import FROM unnest(ARRAY['/x']) AS s",
    ] {
        assert!(forbidden(sql).is_some(), "{sql} passed");
    }
}

#[test]
fn tables_of_ordinary_queries_pass() {
    for sql in [
        "SELECT t.a, u.b, 1.5, t.x * 2.5e3 FROM {a} AS t JOIN {b} u ON t.id = u.id",
        "SELECT t.a FROM {a} t LEFT OUTER JOIN {b} AS u ON lower(t.x) = left(u.y, 2), {c} AS v",
        "SELECT t.a FROM {a} t INNER JOIN {b} USING (id) NATURAL JOIN {c} CROSS JOIN {d} FULL JOIN {e} RIGHT JOIN {f} ON true",
        "SELECT q.a, r.b FROM (SELECT 1 AS a) AS q, LATERAL (SELECT q.a AS b) r, (VALUES (1)) v",
        "SELECT x.a FROM ({a} AS x JOIN {b} AS y ON x.id = y.id) WHERE x.a IS DISTINCT FROM 1",
        "WITH w AS (SELECT 1 AS a), \"W2\" AS NOT MATERIALIZED (SELECT 2 AS a) SELECT w.a, v.a, \"W2\".a FROM w JOIN w AS v ON true, \"W2\"",
        "WITH w AS MATERIALIZED (SELECT 1 AS a) SELECT \"w\".a FROM \"w\"",
        "SELECT item, key FROM {a} AS t CROSS JOIN LATERAL jsonb_array_elements(t.doc) AS item, jsonb_each(t.doc) WITH ORDINALITY AS kv",
        "SELECT t.a, extract(year FROM t.d), trim(both FROM t.s), substring(t.s FROM 2) FROM {a} AS t ORDER BY t.a LIMIT 3",
        "SELECT t.a FROM {a} AS t GROUP BY t.a HAVING count(*) > 1 UNION SELECT u.a FROM {b} AS u EXCEPT SELECT v.a FROM {c} v",
        "SELECT t.a FROM {a} AS t WHERE t.a IN (SELECT u.a FROM {b} AS u) OFFSET 1",
        // `ordinality` is a keyword only after `WITH`, a join's keyword none in quotes.
        "SELECT ordinality.x FROM {a} AS ordinality",
        "SELECT \"cross\".x FROM {a} AS \"cross\", unnest(ARRAY[1]) CROSS JOIN {b}",
    ] {
        assert_eq!(forbidden(sql), None, "{sql}");
    }
}
