//! The SQL check of a pipeline held against a real PostgreSQL (#865).
//!
//! PostgreSQL reads `name.field` as the call `field(name)` when `name`
//! stands for one value. Which names do, it decides by rules of its own:
//! the alias of a function in `FROM`, the function's name, a type's inner
//! name, a column of an argument. Instead of repeating those rules, this
//! test builds queries out of things `FROM` can read, names and shapes,
//! lets PostgreSQL run each, and requires the check to refuse every one
//! PostgreSQL ran: the queries name `length` only as a field, and no
//! table has such a column, so a query that runs has called the function.
//! The inputs are put into the text as the DAG factory puts them
//! (`bi/dags/ulb_plan.py`: `{node}` becomes `schema.table`).

use laravel::db;
use laravel::db::sqlx::postgres::{PgConnectOptions, PgConnection};
use laravel::db::sqlx::{AssertSqlSafe, Connection as _, raw_sql};
use laravel::testing::prelude::*;
use ulb_bundle_bi_platform::pipeline::sample::sample;
use ulb_bundle_bi_platform::pipeline::{Kind, Layer, Node, Spec, validate};

/// The tables of the warehouse the queries read, each a node of the
/// pipeline: `bronze.docs`, and `bronze.length`, whose name is a function's.
const TABLES: [&str; 2] = ["bronze_docs", "bronze_length"];

/// Things that can stand in `FROM` and give a text.
const ITEMS: [&str; 34] = [
    "unnest(ARRAY['/abc'])",
    "unnest(ARRAY[d.doc])",
    "jsonb_array_elements_text('[\"/abc\"]')",
    "json_array_elements_text('[\"/abc\"]')",
    "lower('/abc')",
    "lower(d.doc)",
    "concat('/abc')",
    "format('/abc')",
    "left('/abc', 4)",
    "coalesce('/abc')",
    "coalesce(d.doc)",
    "nullif('/abc', '')",
    "greatest('/abc')",
    "least('/abc')",
    "trim('/abc')",
    "trim(leading FROM '/abc')",
    "trim(trailing FROM '/abc')",
    "substring('/abc' FROM 1)",
    "CAST('/abc' AS text)",
    "CAST('/abc' AS varchar)",
    "CAST('/abc' AS character varying)",
    "CAST('/abc' AS char(4))",
    "CAST('/abc' AS name)",
    "CAST(d.doc AS text)",
    "CAST((d.doc) AS text)",
    "CAST((SELECT '/abc') AS text)",
    "CAST((SELECT q.* FROM (SELECT '/abc') AS q) AS text)",
    "CAST((SELECT doc FROM {bronze_docs} LIMIT 1) AS text)",
    "CAST(CASE WHEN true THEN '/abc' ELSE d.doc END AS text)",
    "CAST(CAST('/abc' AS varchar) AS text)",
    "current_user",
    "current_schema",
    "ROWS FROM (lower('/abc'))",
    "ROWS FROM (unnest(ARRAY['/abc']))",
];

/// What follows the thing: no alias, and each way to write one.
const ALIASES: [&str; 6] = ["", " AS s", " s", " AS \"S\"", " AS docs", " AS s (x)"];

/// Names PostgreSQL may give the thing, and names the query gives it.
const NAMES: [&str; 33] = [
    "s",
    "S",
    "\"S\"",
    "\"s\"",
    "docs",
    "d",
    "doc",
    "q",
    "x",
    "bronze",
    "unnest",
    "jsonb_array_elements_text",
    "json_array_elements_text",
    "lower",
    "concat",
    "format",
    "\"left\"",
    "coalesce",
    "nullif",
    "greatest",
    "least",
    "btrim",
    "ltrim",
    "rtrim",
    "substring",
    "text",
    "varchar",
    "bpchar",
    "name",
    "\"case\"",
    "current_user",
    "\"current_user\"",
    "current_schema",
];

/// Where the thing `{item}` stands and where the field of `{name}` is
/// read. The later shapes also declare `{name}` for a table elsewhere.
const SHAPES: [&str; 12] = [
    "SELECT {name}.length FROM {item}",
    "SELECT {name}.length FROM {bronze_docs} AS d, {item}",
    "SELECT {name}.length FROM {bronze_docs} AS d CROSS JOIN LATERAL {item}",
    "SELECT {name}.length FROM {bronze_docs} AS d JOIN {item} ON true",
    "SELECT {name}.length FROM ({bronze_docs} AS d CROSS JOIN {item})",
    "SELECT 1 FROM {bronze_docs} AS d WHERE EXISTS (SELECT {name}.length FROM {item})",
    "SELECT 1 FROM {bronze_docs} AS d UNION ALL SELECT {name}.length FROM {item}",
    "SELECT DISTINCT FROM {item} WHERE {name}.length > 0",
    "WITH w AS (SELECT {name}.length FROM {item}) SELECT 1 FROM w",
    "SELECT q.x FROM {bronze_docs} AS {name}, LATERAL (SELECT {name}.length AS x FROM {item}) AS q",
    "SELECT q.x FROM (SELECT 1 AS one) AS {name}, LATERAL (SELECT {name}.length AS x FROM {item}) AS q",
    "WITH {name} AS (SELECT 1 AS one) SELECT q.x FROM {name}, LATERAL (SELECT {name}.length AS x FROM {item}) AS q",
];

/// Queries that read `length` as a field, or a table that is no input, by
/// way of the text an input becomes.
const BY_INPUT: [&str; 6] = [
    "SELECT {bronze_length} FROM unnest(ARRAY['/abc']) AS bronze",
    "SELECT {bronze_length} FROM {bronze_docs} AS d, unnest(ARRAY['/abc']) AS bronze",
    "SELECT b{bronze_length} FROM unnest(ARRAY['/abc']) AS bbronze",
    "SELECT 1 FROM {bronze_docs}2",
    "SELECT 1 FROM {bronze_docs}_two",
    "SELECT \"{bronze_length}\".length FROM {bronze_docs} AS d, unnest(ARRAY['/abc']) AS \"bronze.length\"",
];

/// Ordinary queries: PostgreSQL runs them and the check lets them pass.
const FINE: [&str; 9] = [
    "SELECT d.doc, docs.doc, {bronze_docs}.doc FROM {bronze_docs} JOIN {bronze_docs} AS d ON d.doc = docs.doc",
    "SELECT s, length(s) FROM {bronze_docs} AS d CROSS JOIN LATERAL unnest(ARRAY[d.doc]) AS s",
    "SELECT unnest FROM unnest(ARRAY['/abc'])",
    "SELECT q.doc FROM (SELECT d.doc FROM {bronze_docs} AS d) AS q WHERE q.doc IS DISTINCT FROM 'x'",
    "WITH w AS (SELECT doc FROM {bronze_docs}) SELECT w.doc, v.doc FROM w JOIN w AS v ON w.doc = v.doc",
    "SELECT d.doc, e.doc FROM ({bronze_docs} AS d CROSS JOIN {bronze_docs} AS e)",
    "SELECT value FROM {bronze_docs} AS d, jsonb_array_elements_text('[\"a\"]') WITH ORDINALITY AS item",
    "SELECT d.doc, extract(year FROM CAST('2026-01-01' AS timestamp)), trim(both FROM d.doc) FROM {bronze_docs} d",
    "SELECT to_jsonb(d.*), count(*) FROM {bronze_docs} AS d GROUP BY d.*",
];

/// A second session on the test's database, for statements that fail.
async fn second_session() -> PgConnection {
    let database: String = db::query!("SELECT current_database()")
        .scalar()
        .await
        .expect("database")
        .expect("a name");
    let config = laravel::config();
    let source = &config.database.connections[&config.database.default].source;
    let laravel::config::database::Source::Url(url) = source else {
        panic!("the test database is configured by URL");
    };
    let options: PgConnectOptions = url.parse().expect("a PostgreSQL URL");
    PgConnection::connect_with(&options.database(&database))
        .await
        .expect("a second session")
}

/// The warehouse's tables inside a transaction that is never committed.
async fn warehouse() -> PgConnection {
    let mut session = second_session().await;
    raw_sql(
        "BEGIN; CREATE SCHEMA bronze; \
         CREATE TABLE bronze.docs (doc text); INSERT INTO bronze.docs VALUES ('/abc'); \
         CREATE TABLE bronze.docs2 (doc text); CREATE TABLE bronze.docs_two (doc text); \
         CREATE TABLE bronze.length (doc text); SAVEPOINT query",
    )
    .execute(&mut session)
    .await
    .expect("the warehouse's tables");
    session
}

/// Whether PostgreSQL runs `sql` with the inputs put in as the factory
/// puts them.
async fn runs(session: &mut PgConnection, sql: &str) -> bool {
    let mut text = sql.to_owned();
    for node in TABLES {
        let (schema, table) = node.split_once('_').expect("a layer");
        text = text.replace(&format!("{{{node}}}"), &format!("{schema}.{table}"));
    }
    raw_sql("ROLLBACK TO SAVEPOINT query")
        .execute(&mut *session)
        .await
        .expect("back to the savepoint");
    raw_sql(AssertSqlSafe(text)).execute(session).await.is_ok()
}

/// A pipeline whose silver node runs `sql` on the inputs it names.
fn pipeline(sql: &str) -> Spec {
    let mut spec = sample(0);
    let inputs: Vec<String> = TABLES
        .iter()
        .filter(|node| sql.contains(&format!("{{{node}}}")))
        .map(|node| (*node).to_owned())
        .collect();
    spec.nodes = inputs
        .iter()
        .map(|name| Node {
            name: name.clone(),
            doc: String::new(),
            inputs: Vec::new(),
            kind: Kind::Source {
                api: "/api/docs".to_owned(),
                services: vec!["component:default/docs".to_owned()],
            },
        })
        .collect();
    spec.nodes.push(Node {
        name: "silver_out".to_owned(),
        doc: String::new(),
        inputs,
        kind: Kind::Sql {
            layer: Layer::Silver,
            sql: sql.to_owned(),
        },
    });
    spec
}

/// Every query built from the lists.
fn built() -> Vec<String> {
    let mut queries = Vec::new();
    for shape in SHAPES {
        for item in ITEMS {
            for alias in ALIASES {
                for name in NAMES {
                    queries.push(
                        shape
                            .replace("{item}", &format!("{item}{alias}"))
                            .replace("{name}", name),
                    );
                }
            }
        }
    }
    queries
}

#[laravel::test]
async fn every_query_postgresql_runs_as_a_hidden_call_is_refused(_app: Application) {
    let mut session = warehouse().await;
    // The check is not simply strict: ordinary queries run and pass.
    for sql in FINE {
        assert!(runs(&mut session, sql).await, "PostgreSQL did not run {sql}");
        assert_eq!(validate(&pipeline(sql)), Ok(()), "{sql}");
    }
    let mut ran = Vec::new();
    for sql in built().iter().map(String::as_str).chain(BY_INPUT) {
        if runs(&mut session, sql).await {
            ran.push(sql.to_owned());
        }
    }
    session.close().await.expect("closed without a commit");
    // The lists are live: PostgreSQL runs many of the queries, among them
    // the one of the finding, each kind of thing, and every one by input.
    assert!(ran.len() >= 400, "PostgreSQL ran only {} queries", ran.len());
    assert!(ran.contains(&"SELECT s.length FROM {bronze_docs} AS d, unnest(ARRAY['/abc']) AS s".to_owned()));
    for part in [
        "CAST(",
        "ROWS FROM",
        "current_user AS",
        "trim(",
        "bpchar.length",
        "btrim.length",
        "doc.length",
    ] {
        assert!(ran.iter().any(|sql| sql.contains(part)), "no query with `{part}` ran");
    }
    for sql in BY_INPUT {
        assert!(ran.iter().any(|ran| ran == sql), "PostgreSQL did not run {sql}");
    }
    let passed: Vec<&String> = ran.iter().filter(|sql| validate(&pipeline(sql)).is_ok()).collect();
    assert!(
        passed.is_empty(),
        "{} of {} queries PostgreSQL ran passed the check, such as {:?}",
        passed.len(),
        ran.len(),
        &passed[..passed.len().min(5)]
    );
}
