//! Backups (`okf/ops/demo-and-maintenance.md`) on the demo data of every
//! bundle: a backup restores to the same content in every table, and any
//! change to a backup is caught before it is restored.

// Each test runs on a runtime of its own thread; holding the disk lock
// across awaits only makes the other tests' threads wait, as intended.
#![allow(clippy::await_holding_lock)]

use std::path::{Path, PathBuf};

use app::migrations::backup::{self, Manifest};
use laravel::db;
use laravel::testing::prelude::*;

/// The storage disk is one folder for every test of this file: a backup
/// takes all of it, so these tests run one at a time.
static DISK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    DISK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn fresh_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ulb-backup-test-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn password_file(dir: &Path) -> String {
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("demo-password");
    // Built at run time: a literal password reads as a hard-coded secret to CodeQL.
    std::fs::write(&path, format!("demo-{}-{}", std::process::id(), laravel::now())).unwrap();
    path.to_string_lossy().into_owned()
}

async fn seeded_backup(app: &Application, dir: &Path) -> (PathBuf, Manifest) {
    let file = password_file(dir);
    app.command_args(["demo:seed", "--password-file", &file])
        .await
        .assert_successful();
    let target = dir.join("backups");
    app.command_args(["backup:create", "--dir", &target.to_string_lossy()])
        .await
        .assert_successful()
        .assert_error_output_contains("checked");
    let found = backup::list(&target).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    let manifest = backup::verify(&found[0]).unwrap();
    (found[0].clone(), manifest)
}

/// Empties every table but `migrations`, as a fresh, migrated database is,
/// and removes the backup's files from the storage disk.
async fn wipe(manifest: &Manifest) {
    for file in &manifest.files {
        laravel::storage::delete(&file.path).await.unwrap();
    }
    let names: Vec<String> = manifest.tables.iter().map(|table| table.name.clone()).collect();
    db::transaction(async |tx| {
        // Replica mode skips triggers: foreign keys and the event log's append-only guard.
        tx.query("SET LOCAL session_replication_role = replica")
            .statement()
            .await?;
        for name in &names {
            let sql = format!("DELETE FROM {}", backup::ident(name));
            tx.query(db::sqlx::AssertSqlSafe(sql)).statement().await?;
        }
        tx.query("SET LOCAL session_replication_role = origin")
            .statement()
            .await?;
        Ok(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_backup_restores_every_table_to_the_same_content(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("roundtrip");
    let (path, before) = seeded_backup(&app, &dir).await;
    assert!(before.tables.iter().any(|table| table.rows > 0));
    assert!(!before.migrations.is_empty());
    wipe(&before).await;
    app.command_args(["backup:restore", &path.to_string_lossy()])
        .await
        .assert_successful()
        .assert_error_output_contains("Restored");
    let again = dir.join("again");
    app.command_args(["backup:create", "--dir", &again.to_string_lossy()])
        .await
        .assert_successful();
    let after = backup::verify(&backup::list(&again).unwrap()[0]).unwrap();
    for (old, new) in before.tables.iter().zip(&after.tables) {
        assert_eq!(old.name, new.name);
        assert_eq!(
            (old.rows, &old.sha256),
            (new.rows, &new.sha256),
            "table {} differs after restore",
            old.name
        );
    }
    assert_eq!(before.tables.len(), after.tables.len());
    assert!(!before.files.is_empty(), "the demo data stores files");
    for file in &before.files {
        let bytes = laravel::storage::get(&file.path).await.unwrap();
        assert_eq!(
            backup::sha256(&bytes),
            file.sha256,
            "{} differs after restore",
            file.path
        );
    }
    // Sequences moved past the restored ids: a new record gets a fresh id.
    app.command_args([
        "demo:seed",
        "--only",
        "core-identity",
        "--password-file",
        &password_file(&dir),
    ])
    .await
    .assert_successful();
    app.command_args([
        "user:create",
        "new@example.org",
        "Neu",
        "--password-file",
        &password_file(&dir),
    ])
    .await
    .assert_successful();
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Moves the first row (on disk) of every table with two or more rows to
/// the end of the table, without changing any value: a no-op `UPDATE`
/// writes a new row version. Content stays the same, only the place on
/// disk changes, as vacuum and reused space do on a live server.
async fn shuffle_on_disk(manifest: &Manifest) {
    let tables: Vec<(String, String)> = manifest
        .tables
        .iter()
        .filter(|table| table.rows > 1)
        .map(|table| (backup::ident(&table.name), backup::ident(&table.columns[0])))
        .collect();
    db::transaction(async |tx| {
        // Replica mode skips triggers, such as the event log's append-only guard.
        tx.query("SET LOCAL session_replication_role = replica")
            .statement()
            .await?;
        for (table, first) in &tables {
            let sql =
                format!("UPDATE {table} AS t SET {first} = t.{first} WHERE t.ctid = (SELECT min(ctid) FROM {table})");
            tx.query(db::sqlx::AssertSqlSafe(sql)).statement().await?;
        }
        tx.query("SET LOCAL session_replication_role = origin")
            .statement()
            .await?;
        Ok(())
    })
    .await
    .unwrap();
}

#[laravel::test]
async fn a_backup_does_not_depend_on_where_rows_lie_on_disk(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("layout");
    let (_, before) = seeded_backup(&app, &dir).await;
    let moved = before.tables.iter().filter(|table| table.rows > 1).count();
    assert!(moved > 0, "the demo data has tables with several rows");
    shuffle_on_disk(&before).await;
    let again = dir.join("again");
    app.command_args(["backup:create", "--dir", &again.to_string_lossy()])
        .await
        .assert_successful();
    let after = backup::verify(&backup::list(&again).unwrap()[0]).unwrap();
    for (old, new) in before.tables.iter().zip(&after.tables) {
        assert_eq!(
            (&old.name, old.rows, &old.sha256),
            (&new.name, new.rows, &new.sha256),
            "table {} changed with the place of its rows on disk",
            old.name
        );
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn every_change_to_a_backup_is_caught(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("tamper");
    let (path, manifest) = seeded_backup(&app, &dir).await;
    let table = manifest.tables.iter().find(|table| table.rows > 0).unwrap();
    let file = path.join(&table.file);
    let original = std::fs::read(&file).unwrap();

    // Other content with the same row count.
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(
        &mut encoder,
        &"x\n".repeat(usize::try_from(table.rows).unwrap()).into_bytes(),
    )
    .unwrap();
    std::fs::write(&file, encoder.finish().unwrap()).unwrap();
    let error = backup::verify(&path).unwrap_err();
    assert!(error.contains(&format!("{}: checksum differs", table.name)), "{error}");
    app.command_args(["backup:verify", &path.to_string_lossy()])
        .await
        .assert_exit_code(1);
    app.command_args(["backup:restore", &path.to_string_lossy()])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("fails its check");

    // A changed storage file.
    std::fs::write(&file, &original).unwrap();
    let stored = path.join(&manifest.files[0].file);
    let kept = std::fs::read(&stored).unwrap();
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    std::io::Write::write_all(&mut encoder, b"other bytes").unwrap();
    std::fs::write(&stored, encoder.finish().unwrap()).unwrap();
    let error = backup::verify(&path).unwrap_err();
    assert!(
        error.contains(&format!("{}: content differs", manifest.files[0].path)),
        "{error}"
    );
    std::fs::write(&stored, kept).unwrap();

    // A missing file.
    std::fs::remove_file(&file).unwrap();
    let error = backup::verify(&path).unwrap_err();
    assert!(error.starts_with(&format!("{}: ", table.name)), "{error}");

    // A damaged manifest.
    std::fs::write(&file, original).unwrap();
    backup::verify(&path).unwrap();
    std::fs::write(path.join(backup::MANIFEST), "{").unwrap();
    assert!(backup::verify(&path).is_err());
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn restore_never_writes_over_stored_files(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("files-present");
    let (path, manifest) = seeded_backup(&app, &dir).await;
    // Empty tables, but the files are still on the disk.
    let kept: Vec<Vec<u8>> =
        futures_util::future::join_all(manifest.files.iter().map(|file| laravel::storage::get(&file.path)))
            .await
            .into_iter()
            .map(|bytes| bytes.unwrap().to_vec())
            .collect();
    wipe(&manifest).await;
    for (file, bytes) in manifest.files.iter().zip(kept) {
        laravel::storage::put(&file.path, bytes).await.unwrap();
    }
    app.command_args(["backup:restore", &path.to_string_lossy()])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("never overwrites stored files");
    assert_eq!(app::models::User::query().count().await.unwrap(), 0);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn restore_never_writes_over_rows(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("filled");
    let (path, _) = seeded_backup(&app, &dir).await;
    app.command_args(["backup:restore", &path.to_string_lossy()])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("restore needs an empty database");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn restore_refuses_a_backup_of_other_migrations(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("other");
    let (path, mut manifest) = seeded_backup(&app, &dir).await;
    wipe(&manifest).await;
    manifest.migrations.push("2099_01_01_000000_from_the_future".to_owned());
    std::fs::write(path.join(backup::MANIFEST), serde_json::to_vec(&manifest).unwrap()).unwrap();
    app.command_args(["backup:verify", &path.to_string_lossy()])
        .await
        .assert_successful()
        .assert_error_output_contains("restore it with the version that made it");
    app.command_args(["backup:restore", &path.to_string_lossy()])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("does not know (2099_01_01_000000_from_the_future)");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn retention_keeps_the_newest_backups(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("keep");
    let target = dir.join("backups");
    let target = target.to_string_lossy();
    for _ in 0..3 {
        app.command_args(["backup:create", "--dir", &target, "--keep", "2"])
            .await
            .assert_successful();
    }
    assert_eq!(backup::list(Path::new(&*target)).unwrap().len(), 2);
    app.command_args(["backup:list", "--dir", &target])
        .await
        .assert_successful()
        .assert_output_contains("ulb-backup-");
    app.command_args(["backup:create", "--dir", &target, "--keep", "0"])
        .await
        .assert_exit_code(1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn backup_files_are_private(app: Application) {
    let _disk = one_at_a_time();
    use std::os::unix::fs::PermissionsExt;
    let dir = fresh_dir("private");
    let (path, manifest) = seeded_backup(&app, &dir).await;
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o700);
    for file in manifest
        .tables
        .iter()
        .map(|table| table.file.as_str())
        .chain([backup::MANIFEST])
    {
        let mode = std::fs::metadata(path.join(file)).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{file}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Makes the newest migration pending again, as a new version brings one.
async fn one_pending_migration() {
    db::query!("DELETE FROM migrations WHERE id = (SELECT max(id) FROM migrations)")
        .statement()
        .await
        .unwrap();
}

// `migrate:safe` runs this binary's `migrate --force` as a child; under test
// that child is the test harness and fails, after the backup (see
// tests/migration_guard.rs). The real run is in the CI job "Migrations".
#[laravel::test]
async fn migrate_safe_backs_up_before_pending_migrations(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("pre-migrate");
    one_pending_migration().await;
    app.command_args(["migrate:safe", "--backup-dir", &dir.to_string_lossy()])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("Backup ")
        .assert_error_output_contains("migrate failed");
    assert_eq!(backup::list(&dir).unwrap().len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[laravel::test]
async fn migrate_safe_does_not_migrate_when_the_backup_fails(app: Application) {
    let _disk = one_at_a_time();
    one_pending_migration().await;
    app.command_args(["migrate:safe", "--backup-dir", "/proc/ulb-no-backups-here"])
        .await
        .assert_exit_code(1)
        .assert_error_output_contains("no migration ran")
        .assert_error_output_missing("migrate failed");
}

#[laravel::test]
async fn migrate_safe_needs_no_backup_without_pending_migrations(app: Application) {
    let _disk = one_at_a_time();
    let dir = fresh_dir("nothing-pending");
    app.command_args(["migrate:safe", "--backup-dir", &dir.to_string_lossy()])
        .await
        .assert_exit_code(1)
        .assert_error_output_missing("Backup ");
    assert!(backup::list(&dir).unwrap().is_empty());
}

/// A migration that writes rows breaks every restore into a freshly
/// migrated database ("restore needs an empty database"; found with #369,
/// whose first migration seeded two clearances). Migrations create
/// structure only; start values live in code.
#[laravel::test]
async fn a_fresh_migration_leaves_every_table_empty(_app: Application) {
    let names: String = db::transaction(async |tx| {
        tx.query(
            "SELECT string_agg(table_name::text, ',' ORDER BY table_name) FROM information_schema.tables \
             WHERE table_schema = current_schema() AND table_type = 'BASE TABLE'",
        )
        .scalar::<String>()
        .await
    })
    .await
    .unwrap()
    .unwrap_or_default();
    let mut filled = Vec::new();
    // `migrations` is written by migrate itself, `refreshed_database` by the test harness.
    for name in names
        .split(',')
        .filter(|name| !name.is_empty() && !["migrations", "refreshed_database"].contains(name))
    {
        let sql = format!("SELECT count(*) FROM \"{}\"", name.replace('"', "\"\""));
        let count = db::transaction(async |tx| tx.query(db::sqlx::AssertSqlSafe(sql.clone())).scalar::<i64>().await)
            .await
            .unwrap()
            .unwrap_or(0);
        if count > 0 {
            filled.push(name.to_owned());
        }
    }
    assert!(filled.is_empty(), "migrations wrote rows into {filled:?}");
}
