//! The local runner (PIPE-14, #425): `bi/sdk/local_run.py` turns a pipeline
//! file and its fixtures into one SQL script; run on PostgreSQL it must fill
//! the gold table the platform would fill. The script runs in a second
//! session inside a transaction that is rolled back, so it leaves nothing.

use laravel::db;
use laravel::db::sqlx::Connection as _;
use laravel::db::sqlx::postgres::{PgConnectOptions, PgConnection};
use laravel::testing::prelude::*;

const ROOT: &str = env!("CARGO_MANIFEST_DIR");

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

fn script(pipeline: &str, fixtures: Option<&str>) -> std::process::Output {
    let mut command = std::process::Command::new("python3");
    command.args([
        "-I",
        "-B",
        &format!("{ROOT}/bi/sdk/local_run.py"),
        &format!("{ROOT}/{pipeline}"),
    ]);
    if let Some(dir) = fixtures {
        command.args(["--fixtures", &format!("{ROOT}/{dir}")]);
    }
    command.output().expect("python3 runs")
}

#[laravel::test]
async fn the_local_runner_fills_the_demo_gold_table_from_fixtures_req_pipe_14_1_89af(_app: Application) {
    let out = script(
        "bi/pipelines/opac_tickets.py",
        Some("bi/pipelines/fixtures/opac_tickets"),
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let sql = String::from_utf8(out.stdout).expect("UTF-8 script");

    let mut session = second_session().await;
    let mut tx = session.begin().await.expect("begin");
    laravel::db::sqlx::raw_sql(laravel::db::sqlx::AssertSqlSafe(sql))
        .execute(&mut *tx)
        .await
        .expect("the script runs");
    let rows: Vec<(String, String, String, i64)> = laravel::db::sqlx::query_as(
        "SELECT day::text, state, channel, ticket_count FROM gold.opac_tickets_per_day \
         ORDER BY day, state, channel",
    )
    .fetch_all(&mut *tx)
    .await
    .expect("the gold table");
    tx.rollback().await.expect("rollback");

    let expected = [
        ("2026-12-14", "closed", "portal", 1),
        ("2026-12-14", "open", "mail", 2),
        ("2026-12-15", "open", "portal", 1),
    ];
    let expected: Vec<(String, String, String, i64)> = expected
        .iter()
        .map(|(d, s, c, n)| ((*d).to_owned(), (*s).to_owned(), (*c).to_owned(), *n))
        .collect();
    assert_eq!(rows, expected);
}

#[test]
fn the_local_runner_refuses_a_file_without_a_pipeline() {
    // The runner reads files through the SDK; a file outside the format
    // must fail before any SQL is printed, never half a script.
    let file = std::env::temp_dir().join(format!("ulb-local-run-{}.py", std::process::id()));
    std::fs::write(&file, "import os\n").expect("write");
    let out = std::process::Command::new("python3")
        .args(["-I", "-B", &format!("{ROOT}/bi/sdk/local_run.py")])
        .arg(&file)
        .output()
        .expect("python3 runs");
    std::fs::remove_file(&file).expect("cleanup");
    assert!(!out.status.success(), "a broken file must fail");
    assert!(out.stdout.is_empty(), "no SQL for a broken file");
}

/// The DAG factory's own tests (`bi/dags/test_ulb_dags.py`): names, order,
/// cycles, records, one broken pipeline, redirects (#376 review).
#[test]
fn the_dag_factory_passes_its_own_tests() {
    let out = std::process::Command::new("python3")
        .args(["-I", "-B", &format!("{ROOT}/bi/dags/test_ulb_dags.py")])
        .output()
        .expect("python3 runs");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}
