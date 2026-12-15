//! Migration guard (#176, MIG-06 in `okf/ops/migrations.md`): only one
//! process migrates at a time, and a database that recorded a migration
//! this binary does not know is refused (no downgrade onto a newer schema).
//! `migrate:safe` is the command the deployment runs; the start check runs
//! at every boot.

pub mod backup;
mod console;
pub mod runtime_login;

use std::collections::BTreeSet;

use laravel::db;

/// Key of the PostgreSQL advisory lock held while migrating; spells
/// `ulb_mig`, far from the small keys of the write locks.
pub const MIGRATE_LOCK: i64 = 0x0075_6c62_5f6d_6967;

/// The recorded migrations that `known` does not contain, in their order.
#[must_use]
pub fn unknown<'a>(recorded: &'a [String], known: &BTreeSet<&str>) -> Vec<&'a str> {
    recorded
        .iter()
        .map(String::as_str)
        .filter(|name| !known.contains(name))
        .collect()
}

/// Whether `migrate:safe --backup-dir` backs up first: the database was
/// migrated before (a fresh one has nothing to save) and this version
/// brings migrations it has not recorded.
#[must_use]
pub fn backup_needed(recorded: &[String], known: &BTreeSet<&str>) -> bool {
    let recorded: BTreeSet<&str> = recorded.iter().map(String::as_str).collect();
    !recorded.is_empty() && known.iter().any(|name| !recorded.contains(name))
}

/// The `APP_ENV` values in which `migrate:safe` may migrate a database
/// with data without a backup first (#179, MIG-08).
pub const UNGUARDED_ENVIRONMENTS: [&str; 2] = ["local", "testing"];

/// Refuses to migrate a database with data without `--backup-dir` outside
/// [`UNGUARDED_ENVIRONMENTS`] (#179, MIG-08): production and every other
/// shared environment take a checked backup before each migration.
///
/// # Errors
///
/// The message to stop `migrate:safe` with.
pub fn require_backup(app_env: &str, backup_dir: bool, needed: bool) -> Result<(), String> {
    if backup_dir || !needed || UNGUARDED_ENVIRONMENTS.contains(&app_env) {
        return Ok(());
    }
    Err(format!(
        "no migration ran: APP_ENV `{app_env}` needs a checked backup before migrating a database with data; \
         pass --backup-dir (Compose passes /app/storage/backups, MIG-08 in okf/ops/migrations.md)"
    ))
}

/// The refusal text for `unknown` migrations.
#[must_use]
pub fn refusal(unknown: &[&str]) -> String {
    format!(
        "the database recorded {} migration(s) this version does not know: {}. It was migrated by a newer \
         version; run that version or restore the backup (MIG-06, okf/ops/migrations.md)",
        unknown.len(),
        unknown.join(", ")
    )
}

/// The names in the table `migrations`; empty when there is no such table.
///
/// # Errors
///
/// A database error.
pub async fn recorded() -> laravel::Result<Vec<String>> {
    let exists: Option<bool> = db::query!("SELECT to_regclass('migrations') IS NOT NULL")
        .scalar()
        .await?;
    if exists != Some(true) {
        return Ok(Vec::new());
    }
    let rows = db::query!("SELECT migration FROM migrations ORDER BY id")
        .select()
        .await?;
    rows.iter().map(|row| row.try_get("migration")).collect()
}

/// Refuses when the database recorded a migration that `known` lacks.
///
/// # Errors
///
/// The refusal, or a database error.
pub async fn check(known: &BTreeSet<&str>) -> laravel::Result<()> {
    let recorded = recorded().await?;
    let unknown = unknown(&recorded, known);
    if unknown.is_empty() {
        Ok(())
    } else {
        Err(laravel::abort_with(500, refusal(&unknown)))
    }
}

/// The check at every boot, against this binary's migrations. A database
/// that cannot be reached yet (first start, `migrate` creating it) is left
/// to the framework, which reports it on first use.
///
/// # Errors
///
/// The refusal.
pub async fn start_check() -> laravel::Result<()> {
    let migrations = crate::app::migrations();
    let known: BTreeSet<&str> = migrations.by_name().into_keys().collect();
    match recorded().await {
        Ok(recorded) => {
            let unknown = unknown(&recorded, &known);
            if unknown.is_empty() {
                Ok(())
            } else {
                Err(laravel::abort_with(500, refusal(&unknown)))
            }
        }
        Err(_) => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outside_development_a_pending_migration_needs_a_backup_dir() {
        for env in ["production", "staging", "demo", ""] {
            let problem = require_backup(env, false, true).unwrap_err();
            assert!(problem.starts_with("no migration ran"), "{env}: {problem}");
            assert!(problem.contains("--backup-dir"), "{env}: {problem}");
            assert_eq!(require_backup(env, true, true), Ok(()), "{env}");
            assert_eq!(require_backup(env, false, false), Ok(()), "{env}");
        }
        for env in UNGUARDED_ENVIRONMENTS {
            assert_eq!(require_backup(env, false, true), Ok(()), "{env}");
        }
    }

    #[test]
    fn only_recorded_names_outside_the_known_set_are_unknown() {
        let recorded = ["a".to_owned(), "z".to_owned(), "b".to_owned(), "y".to_owned()];
        let known: BTreeSet<&str> = ["a", "b", "c"].into_iter().collect();
        assert_eq!(unknown(&recorded, &known), ["z", "y"]);
        assert_eq!(unknown(&[], &known), Vec::<&str>::new());
        assert_eq!(unknown(&recorded[..1], &known), Vec::<&str>::new());
    }

    #[test]
    fn the_refusal_names_every_unknown_migration() {
        assert_eq!(
            refusal(&["2027_01_01_000000_x", "2027_01_02_000000_y"]),
            "the database recorded 2 migration(s) this version does not know: 2027_01_01_000000_x, \
             2027_01_02_000000_y. It was migrated by a newer version; run that version or restore the backup \
             (MIG-06, okf/ops/migrations.md)"
        );
    }

    #[test]
    fn a_backup_comes_first_only_for_pending_migrations_on_a_used_database() {
        let known: BTreeSet<&str> = ["a", "b"].into_iter().collect();
        let names = |list: &[&str]| list.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        assert!(backup_needed(&names(&["a"]), &known));
        assert!(!backup_needed(&names(&["a", "b"]), &known));
        assert!(!backup_needed(&[], &known));
    }

    #[test]
    fn the_lock_key_spells_ulb_mig() {
        assert_eq!(MIGRATE_LOCK.to_be_bytes(), *b"\0ulb_mig");
    }
}
