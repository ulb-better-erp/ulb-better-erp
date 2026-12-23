//! The warehouse at run time (#412, `okf/architecture/bi-platform.md`):
//! a tile query runs on the warehouse server (`bi-db`) with the read role
//! of its model's class, `bi_read_v1` for `gold_v1` and `bi_read_v2` for
//! `gold_v2`, so even a fault of the compiler cannot read above the class.
//! Each role's URL is in a secret file (`ULB_BI_READ_V1_URL_FILE`,
//! `ULB_BI_READ_V2_URL_FILE`); the platform never holds the pipeline's
//! login. Every statement runs in its own transaction with a statement
//! timeout. Without a configured role the query answers `503`; under
//! `APP_ENV=testing` it runs on the application's own database, where the
//! tests create the gold tables.

use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};

use laravel::config::Section;
use laravel::db::sqlx::postgres::{PgPool, PgPoolOptions};
use laravel::db::sqlx::{self, AssertSqlSafe};
use serde_json::Value;
use ulb_bundle_bi_platform::query::{Compiled, TIMEOUT_MS};

/// The secret files of the read roles.
#[derive(Debug, Clone, Section)]
pub struct Warehouse {
    /// Path of the file that holds the URL of the role `bi_read_v1`.
    #[env("ULB_BI_READ_V1_URL_FILE")]
    pub v1_url_file: Option<String>,
    /// Path of the file that holds the URL of the role `bi_read_v2`.
    #[env("ULB_BI_READ_V2_URL_FILE")]
    pub v2_url_file: Option<String>,
}

/// The group minimum of aggregates (CLS-01.4).
#[derive(Debug, Clone, Section)]
pub struct GroupMinimum {
    /// The fewest rows a group must hold for a person cleared only for the
    /// KPI class of its sources; 5 when unset.
    #[env("ULB_BI_MIN_GROUP_ROWS")]
    pub min_group_rows: Option<u64>,
}

/// The default of [`GroupMinimum::min_group_rows`] (CLS-01.4) [V].
pub const MIN_GROUP_ROWS: u64 = 5;

/// The fewest rows of a group for a person cleared only for the KPI class
/// (CLS-01.4): the configured value, at least 2, else [`MIN_GROUP_ROWS`].
#[must_use]
pub fn min_group_rows() -> u64 {
    minimum_of(laravel::config().section::<GroupMinimum>().min_group_rows)
}

/// The group minimum for a `configured` value: at least 2, else
/// [`MIN_GROUP_ROWS`].
#[must_use]
pub fn minimum_of(configured: Option<u64>) -> u64 {
    configured.map_or(MIN_GROUP_ROWS, |least| least.max(2))
}

/// One pool per secret file, opened on first use.
static POOLS: LazyLock<Mutex<BTreeMap<String, PgPool>>> = LazyLock::new(|| Mutex::new(BTreeMap::new()));

fn unavailable(problem: &str) -> laravel::Error {
    laravel::abort_with(503, format!("the BI warehouse is not available: {problem}"))
}

/// The pool of the read role of `schema`, from its secret file.
///
/// # Errors
///
/// `503` when no role is configured for `schema` or its file does not
/// hold a Postgres URL.
pub fn pool(schema: &str) -> laravel::Result<PgPool> {
    let config = laravel::config();
    let section = config.section::<Warehouse>();
    pool_of(section, schema)
}

/// The pool of the read role of `schema` as `section` configures it; a
/// file read once is not read again.
///
/// # Errors
///
/// `503` when `section` names no file for `schema`, the file cannot be
/// read or does not hold a Postgres URL.
pub fn pool_of(section: &Warehouse, schema: &str) -> laravel::Result<PgPool> {
    let file = match schema {
        "gold_v1" => section.v1_url_file.clone(),
        "gold_v2" => section.v2_url_file.clone(),
        _ => None,
    }
    .ok_or_else(|| unavailable(&format!("no read role configured for {schema}")))?;
    if let Some(pool) = POOLS.lock().map_err(|_| unavailable("lock"))?.get(&file) {
        return Ok(pool.clone());
    }
    let url = std::fs::read_to_string(&file).map_err(|error| unavailable(&format!("{}", error.kind())))?;
    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect_lazy(url.trim())
        .map_err(|_| unavailable("the read role's URL is no Postgres URL"))?;
    POOLS
        .lock()
        .map_err(|_| unavailable("lock"))?
        .insert(file, pool.clone());
    Ok(pool)
}

fn rows(text: Option<String>) -> laravel::Result<Value> {
    serde_json::from_str(text.as_deref().unwrap_or("[]")).map_err(|error| laravel::abort_with(500, error.to_string()))
}

/// Runs `compiled` with the read role of `schema`; the rows as a JSON array.
///
/// # Errors
///
/// `503` without a configured role or when the warehouse fails (the
/// message says no more), `504` on the statement timeout.
pub async fn run(schema: &str, compiled: &Compiled) -> laravel::Result<Value> {
    if laravel::config().app.env.as_str() == "testing" {
        return run_here(compiled).await;
    }
    run_on(&pool(schema)?, compiled, TIMEOUT_MS).await
}

/// Runs `compiled` on `pool` in a read-only transaction that the server
/// ends after `timeout_ms`.
///
/// # Errors
///
/// `503` when the statement fails, such as a table the role may not read;
/// `504` on the timeout.
pub async fn run_on(pool: &PgPool, compiled: &Compiled, timeout_ms: u32) -> laravel::Result<Value> {
    let mut tx = pool.begin().await.map_err(|_| unavailable("no connection"))?;
    for setting in [
        "SET TRANSACTION READ ONLY".to_owned(),
        format!("SET LOCAL statement_timeout = {timeout_ms}"),
    ] {
        sqlx::query(AssertSqlSafe(setting))
            .execute(&mut *tx)
            .await
            .map_err(|_| unavailable("no connection"))?;
    }
    let mut query = sqlx::query_scalar::<_, Option<String>>(AssertSqlSafe(compiled.sql.clone()));
    for param in &compiled.params {
        query = query.bind(param.clone());
    }
    let text = query.fetch_one(&mut *tx).await.map_err(|error| match error {
        sqlx::Error::Database(db) if db.code().as_deref() == Some("57014") => {
            laravel::abort_with(504, "the query took too long; narrow the time range or the dimensions")
        }
        _ => unavailable("the query failed"),
    })?;
    tx.rollback().await.map_err(|_| unavailable("no connection"))?;
    rows(text)
}

/// Tests only: the application's database holds the gold tables.
async fn run_here(compiled: &Compiled) -> laravel::Result<Value> {
    let connection = laravel::db::default_connection()?;
    let mut query = connection.query(AssertSqlSafe(compiled.sql.clone()));
    for param in &compiled.params {
        query = query.bind(param.clone());
    }
    let text: Option<String> = query.scalar().await?;
    rows(text)
}
