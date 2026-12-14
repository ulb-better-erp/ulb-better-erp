//! The database side of backups: reading a snapshot with `COPY ... TO
//! STDOUT` and loading it with `COPY ... FROM STDIN`, on the transaction's
//! own connection (`Transaction::native`).

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use laravel::db::{self, sqlx};
use sqlx::PgConnection;
use sqlx::postgres::Postgres;

use super::{
    FileEntry, MANIFEST, MIGRATIONS_TABLE, Manifest, PARTIAL, STORAGE, TableEntry, Tally, check_migrations, data_file,
    directory_name, ident, load_order, read_gz, read_manifest, sha256, stored_file,
};

fn fail(message: impl Into<String>) -> laravel::Error {
    laravel::abort_with(500, message.into())
}

fn io(path: &Path, error: &std::io::Error) -> laravel::Error {
    fail(format!("{}: {error}", path.display()))
}

/// Tables of the application schema, sorted, without [`MIGRATIONS_TABLE`].
async fn tables(conn: &mut PgConnection) -> laravel::Result<Vec<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT c.relname::text FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = current_schema() AND c.relkind = 'r' ORDER BY 1",
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(name,)| name)
        .filter(|name| name != MIGRATIONS_TABLE)
        .collect())
}

/// Columns `COPY` can write back: not dropped, not generated.
async fn columns(conn: &mut PgConnection, table: &str) -> laravel::Result<Vec<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT a.attname::text FROM pg_attribute a \
         JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = current_schema() AND c.relname = $1 AND a.attnum > 0 \
           AND NOT a.attisdropped AND a.attgenerated = '' ORDER BY a.attnum",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(name,)| name).collect())
}

/// `(table, referenced table)` of every foreign key in the schema.
async fn references(conn: &mut PgConnection) -> laravel::Result<Vec<(String, String)>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT t.relname::text, r.relname::text FROM pg_constraint k \
         JOIN pg_class t ON t.oid = k.conrelid JOIN pg_class r ON r.oid = k.confrelid \
         JOIN pg_namespace n ON n.oid = t.relnamespace \
         WHERE k.contype = 'f' AND n.nspname = current_schema()",
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows)
}

/// The recorded migrations, in order; empty without the table.
async fn migrations(conn: &mut PgConnection) -> laravel::Result<Vec<String>> {
    let exists: (bool,) = sqlx::query_as("SELECT to_regclass('migrations') IS NOT NULL")
        .fetch_one(&mut *conn)
        .await?;
    if !exists.0 {
        return Ok(Vec::new());
    }
    let rows: Vec<(String,)> = sqlx::query_as("SELECT migration FROM migrations ORDER BY id")
        .fetch_all(&mut *conn)
        .await?;
    Ok(rows.into_iter().map(|(name,)| name).collect())
}

async fn count(conn: &mut PgConnection, table: &str) -> laravel::Result<u64> {
    let sql = format!("SELECT count(*) FROM {}", ident(table));
    let (rows,): (i64,) = sqlx::query_as(sqlx::AssertSqlSafe(sql)).fetch_one(&mut *conn).await?;
    Ok(u64::try_from(rows).unwrap_or(0))
}

fn column_list(columns: &[String]) -> String {
    columns
        .iter()
        .map(|column| ident(column))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The primary key columns of `table`, in key order; empty without one.
async fn primary_key(conn: &mut PgConnection, table: &str) -> laravel::Result<Vec<String>> {
    let rows: Vec<(String,)> = sqlx::query_as(
        "SELECT a.attname::text FROM pg_index i \
         JOIN pg_class c ON c.oid = i.indrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
         JOIN LATERAL unnest(i.indkey) WITH ORDINALITY AS k(attnum, position) ON true \
         JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum = k.attnum \
         WHERE n.nspname = current_schema() AND c.relname = $1 AND i.indisprimary ORDER BY k.position",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows.into_iter().map(|(name,)| name).collect())
}

/// The `COPY ... TO STDOUT` of a table: rows in primary key order, so the
/// same content gives the same file and checksum wherever its rows lie on
/// disk (vacuum and reused space move them).
fn copy_out(table: &str, columns: &[String], key: &[String]) -> String {
    if key.is_empty() {
        return format!("COPY {} ({}) TO STDOUT", ident(table), column_list(columns));
    }
    format!(
        "COPY (SELECT {} FROM {} ORDER BY {}) TO STDOUT",
        column_list(columns),
        ident(table),
        column_list(key)
    )
}

/// Writes one table into `path` and returns its entry.
async fn dump_table(conn: &mut PgConnection, dir: &Path, table: &str) -> laravel::Result<TableEntry> {
    let columns = columns(conn, table).await?;
    let file = data_file(table);
    let path = dir.join(&file);
    let mut out = flate2::write::GzEncoder::new(
        create_private(&path).map_err(|error| io(&path, &error))?,
        flate2::Compression::default(),
    );
    let mut tally = Tally::default();
    let key = primary_key(conn, table).await?;
    let statement = copy_out(table, &columns, &key);
    let mut stream = conn.copy_out_raw(&statement).await?;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        tally.add(&chunk);
        out.write_all(&chunk).map_err(|error| io(&path, &error))?;
    }
    drop(stream);
    out.finish()
        .and_then(|file| file.sync_all())
        .map_err(|error| io(&path, &error))?;
    let (rows, sha256) = tally.finish();
    Ok(TableEntry {
        name: table.to_owned(),
        columns,
        rows,
        sha256,
        file,
    })
}

/// A file only its owner reads (`0600`), as the backup holds every record.
fn create_private(path: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn create_private_dir(path: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

/// Reads every table into a new partial directory under `root`.
async fn snapshot(conn: &mut PgConnection, root: &Path) -> laravel::Result<(PathBuf, Manifest)> {
    let (stamp, created_at, server_version): (String, String, String) = sqlx::query_as(
        "SELECT to_char(clock_timestamp() AT TIME ZONE 'UTC', 'YYYYMMDD\"T\"HH24MISS.MS\"Z\"'), \
                to_char(clock_timestamp() AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS\"Z\"'), \
                current_setting('server_version')",
    )
    .fetch_one(&mut *conn)
    .await?;
    let partial = root.join(format!("{}{PARTIAL}", directory_name(&stamp)));
    create_private_dir(&partial).map_err(|error| io(&partial, &error))?;
    let mut entries = Vec::new();
    for table in tables(conn).await? {
        entries.push(dump_table(conn, &partial, &table).await?);
    }
    let manifest = Manifest {
        format: super::FORMAT.to_owned(),
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        created_at,
        server_version,
        migrations: migrations(conn).await?,
        tables: entries,
        files: Vec::new(),
    };
    Ok((partial, manifest))
}

/// Every path of the default storage disk, sorted.
async fn disk_paths() -> laravel::Result<Vec<String>> {
    let mut stream = laravel::storage::all_files("")?;
    let mut paths = Vec::new();
    while let Some(path) = stream.next().await {
        paths.push(path?);
    }
    paths.sort();
    Ok(paths)
}

/// Copies the storage disk into `dir/storage`. After the database snapshot:
/// a file is written before its row commits, so every row of the snapshot
/// finds its file; a file without a row is harmless.
async fn dump_files(dir: &Path) -> laravel::Result<Vec<FileEntry>> {
    let folder = dir.join(STORAGE);
    create_private_dir(&folder).map_err(|error| io(&folder, &error))?;
    let mut entries = Vec::new();
    for (index, path) in disk_paths().await?.into_iter().enumerate() {
        let bytes = laravel::storage::get(&path).await?;
        let file = stored_file(index);
        let target = dir.join(&file);
        let mut out = flate2::write::GzEncoder::new(
            create_private(&target).map_err(|error| io(&target, &error))?,
            flate2::Compression::default(),
        );
        out.write_all(&bytes)
            .and_then(|()| out.finish())
            .and_then(|file| file.sync_all())
            .map_err(|error| io(&target, &error))?;
        entries.push(FileEntry {
            path,
            size: bytes.len() as u64,
            sha256: sha256(&bytes),
            file,
        });
    }
    Ok(entries)
}

/// Takes a backup into a new directory under `root` and returns its path.
/// The snapshot is one `REPEATABLE READ, READ ONLY` transaction, so the
/// tables agree with each other while the application keeps writing. The
/// directory gets its final name only after [`super::verify`] passed.
///
/// # Errors
///
/// A database or file error; the partial directory is left for inspection.
pub async fn create(root: &Path) -> laravel::Result<(PathBuf, Manifest)> {
    std::fs::create_dir_all(root).map_err(|error| io(root, &error))?;
    let connection = db::default_connection_for::<Postgres>()?;
    let (partial, manifest) = if let Ok(mut pooled) = connection.acquire().await {
        let conn: &mut PgConnection = &mut pooled;
        // Outside a transaction every statement is one, so both times agree;
        // the test harness hands out a connection inside its transaction.
        let (inside,): (bool,) = sqlx::query_as("SELECT transaction_timestamp() <> statement_timestamp()")
            .fetch_one(&mut *conn)
            .await?;
        if inside {
            snapshot(conn, root).await?
        } else {
            // A connection of its own: one REPEATABLE READ, READ ONLY snapshot.
            sqlx::query("BEGIN ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                .execute(&mut *conn)
                .await?;
            let taken = snapshot(conn, root).await;
            sqlx::query("ROLLBACK").execute(&mut *conn).await?;
            taken?
        }
    } else {
        // Inside a transaction of this process: its snapshot holds.
        connection
            .transaction(async |tx| {
                let mut native = tx.native().await?;
                snapshot(&mut native, root).await
            })
            .await?
    };
    let mut manifest = manifest;
    manifest.files = dump_files(&partial).await?;
    let path = partial.join(MANIFEST);
    let json = serde_json::to_vec_pretty(&manifest).map_err(|error| fail(error.to_string()))?;
    let mut file = create_private(&path).map_err(|error| io(&path, &error))?;
    file.write_all(&json)
        .and_then(|()| file.sync_all())
        .map_err(|error| io(&path, &error))?;
    super::verify(&partial).map_err(|problems| fail(format!("the new backup fails its check:\n{problems}")))?;
    let name = partial
        .file_name()
        .map(|name| name.to_string_lossy().trim_end_matches(PARTIAL).to_owned())
        .ok_or_else(|| fail("backup directory without a name"))?;
    let done = root.join(name);
    std::fs::rename(&partial, &done).map_err(|error| io(&done, &error))?;
    Ok((done, manifest))
}

/// What a restore loaded.
#[derive(Debug)]
pub struct Restored {
    /// Tables loaded.
    pub tables: usize,
    /// Rows loaded.
    pub rows: u64,
    /// Storage files written.
    pub files: usize,
}

/// Loads the backup in `dir` into the default database, which must be
/// migrated to exactly the backup's migrations (by this version) and hold
/// no row in any other table, and whose storage disk has none of the
/// backup's files. The tables load in one transaction (a failure leaves
/// the database empty); the files are written after it commits.
///
/// # Errors
///
/// A failed check of the backup, other migrations, a table that holds rows,
/// a row count that differs after loading, or a database error.
pub async fn restore(dir: &Path, known: &BTreeSet<&str>) -> laravel::Result<Restored> {
    let manifest = super::verify(dir).map_err(|problems| fail(format!("the backup fails its check:\n{problems}")))?;
    let connection = db::default_connection_for::<Postgres>()?;
    let restored = connection
        .transaction(async |tx| {
            let mut native = tx.native().await?;
            let conn: &mut PgConnection = &mut native;
            check_migrations(&manifest.migrations, &migrations(conn).await?, known).map_err(fail)?;
            let present = tables(conn).await?;
            let mut filled = Vec::new();
            for table in &present {
                if count(conn, table).await? > 0 {
                    filled.push(table.as_str());
                }
            }
            if !filled.is_empty() {
                return Err(fail(format!(
                    "restore needs an empty database; these tables hold rows: {}",
                    filled.join(", ")
                )));
            }
            let mut stored = Vec::new();
            for file in &manifest.files {
                if laravel::storage::exists(&file.path).await? {
                    stored.push(file.path.as_str());
                }
            }
            if !stored.is_empty() {
                return Err(fail(format!(
                    "restore never overwrites stored files; these exist: {}",
                    stored.join(", ")
                )));
            }
            let in_backup: Vec<String> = manifest.tables.iter().map(|table| table.name.clone()).collect();
            if in_backup != present {
                return Err(fail("the tables of the database differ from the backup's"));
            }
            let order = load_order(&in_backup, &references(conn).await?).map_err(fail)?;
            let mut rows = 0;
            for name in &order {
                let table = manifest
                    .tables
                    .iter()
                    .find(|table| &table.name == name)
                    .ok_or_else(|| fail(format!("{name}: not in the manifest")))?;
                rows += load_table(conn, dir, table).await?;
            }
            for name in &order {
                reset_sequences(conn, name).await?;
            }
            Ok(Restored {
                tables: order.len(),
                rows,
                files: 0,
            })
        })
        .await?;
    for file in &manifest.files {
        let path = dir.join(&file.file);
        let bytes = read_gz(&path).map_err(|error| io(&path, &error))?;
        laravel::storage::put(&file.path, bytes).await?;
    }
    Ok(Restored {
        files: manifest.files.len(),
        ..restored
    })
}

async fn load_table(conn: &mut PgConnection, dir: &Path, table: &TableEntry) -> laravel::Result<u64> {
    let path = dir.join(&table.file);
    let mut reader = flate2::read::GzDecoder::new(std::fs::File::open(&path).map_err(|error| io(&path, &error))?);
    let statement = format!(
        "COPY {} ({}) FROM STDIN",
        ident(&table.name),
        column_list(&table.columns)
    );
    let mut copy = conn.copy_in_raw(&statement).await?;
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = match reader.read(&mut buffer) {
            Ok(read) => read,
            Err(error) => {
                copy.abort(error.to_string()).await?;
                return Err(io(&path, &error));
            }
        };
        if read == 0 {
            break;
        }
        copy.send(&buffer[..read]).await?;
    }
    let loaded = copy.finish().await?;
    if loaded != table.rows {
        return Err(fail(format!(
            "{}: loaded {loaded} rows, the manifest says {}",
            table.name, table.rows
        )));
    }
    Ok(loaded)
}

/// Sets every sequence of `table` past its largest value, so new rows do
/// not collide with restored ids.
async fn reset_sequences(conn: &mut PgConnection, table: &str) -> laravel::Result<()> {
    let owned: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.attname::text, pg_get_serial_sequence(quote_ident($1), a.attname)::text \
         FROM pg_attribute a JOIN pg_class c ON c.oid = a.attrelid JOIN pg_namespace n ON n.oid = c.relnamespace \
         WHERE n.nspname = current_schema() AND c.relname = $1 AND a.attnum > 0 AND NOT a.attisdropped \
           AND pg_get_serial_sequence(quote_ident($1), a.attname) IS NOT NULL",
    )
    .bind(table)
    .fetch_all(&mut *conn)
    .await?;
    for (column, sequence) in owned {
        let sql = format!(
            "SELECT setval($1::regclass, COALESCE((SELECT max({}) FROM {}), 0) + 1, false)",
            ident(&column),
            ident(table)
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(sequence)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// The manifest of the backup in `dir`, for listing.
///
/// # Errors
///
/// An unreadable manifest.
pub fn manifest_of(dir: &Path) -> laravel::Result<Manifest> {
    read_manifest(dir).map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::copy_out;

    #[test]
    fn rows_are_copied_in_key_order_when_there_is_a_key() {
        let columns = ["id".to_owned(), "name".to_owned()];
        assert_eq!(
            copy_out("users", &columns, &["id".to_owned()]),
            "COPY (SELECT \"id\", \"name\" FROM \"users\" ORDER BY \"id\") TO STDOUT"
        );
        assert_eq!(
            copy_out("users", &columns, &[]),
            "COPY \"users\" (\"id\", \"name\") TO STDOUT"
        );
    }
}
