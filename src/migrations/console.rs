//! `migrate:safe`: `migrate --force` under the advisory lock, after the
//! check for unknown migrations (MIG-06). The framework's migrator is not
//! public, so the command holds the lock in a transaction and runs this
//! binary's own `migrate --force` as a child process meanwhile; a second
//! `migrate:safe` waits for the lock and then finds nothing pending.

use std::collections::BTreeSet;

use laravel::console::{Console, command};
use laravel::container::Inject;
use laravel::db::{self, Migrations};

use super::MIGRATE_LOCK;

/// Run the pending migrations: one process at a time, never onto a database
/// that a newer version migrated (okf/ops/migrations.md, MIG-06). With
/// `--runtime-login`, then create or renew the application's runtime login
/// (#147, `okf/ops/database-roles.md`).
#[command("migrate:safe")]
async fn migrate_safe(
    migrations: Inject<Migrations>,
    /// The runtime login to create or renew afterwards, such as `ulb_app`.
    #[arg(long)]
    runtime_login: Option<String>,
    /// File with the runtime login's password; required with `--runtime-login`.
    #[arg(long)]
    runtime_password_file: Option<String>,
    /// Back up into this directory first when migrations are pending and the
    /// database has data; no migration runs if the backup fails.
    #[arg(long)]
    backup_dir: Option<std::path::PathBuf>,
    /// How many backups to keep in `--backup-dir`.
    #[arg(long, default_value_t = 7)]
    backup_keep: usize,
    console: &mut Console,
) -> laravel::Result<u8> {
    let runtime = match super::runtime_login::pair(runtime_login, runtime_password_file) {
        Ok(runtime) => runtime,
        Err(problem) => {
            console.error(problem);
            return Ok(1);
        }
    };
    let known: BTreeSet<&str> = migrations.by_name().into_keys().collect();
    if let Some(dir) = backup_dir {
        let recorded = super::recorded().await?;
        if super::backup_needed(&recorded, &known)
            && let Err(error) = super::backup::console::take(&dir, backup_keep.max(1), console).await
        {
            console.error(format!("no migration ran: the backup before it failed: {error}"));
            return Ok(1);
        }
    }
    let exe = std::env::current_exe().map_err(|error| laravel::abort_with(500, error.to_string()))?;
    let status = db::transaction(async |tx| {
        let key = MIGRATE_LOCK;
        db::query!(tx, "SELECT pg_advisory_xact_lock({key})")
            .statement()
            .await?;
        super::check(&known).await?;
        // Blocking is fine: this command does nothing else meanwhile.
        // This process already resolved `NAME_FILE` into `NAME`; the child
        // would see both and refuse to start.
        let env: std::collections::BTreeMap<String, String> = std::env::vars().collect();
        let mut child = std::process::Command::new(&exe);
        for key in ulb_core::env_files::resolved_file_vars(&env) {
            child.env_remove(key);
        }
        let status = child
            .args(["migrate", "--force"])
            .status()
            .map_err(|error| laravel::abort_with(500, format!("migrate: {error}")))?;
        Ok(status)
    })
    .await;
    match judge(status) {
        Ok(()) => {
            let Some((login, password)) = runtime else { return Ok(0) };
            Ok(super::runtime_login::create(&login, &password, console).await)
        }
        Err(problem) => {
            console.error(problem);
            Ok(1)
        }
    }
}

/// What the run of the child `migrate --force` means: nothing to report
/// when it succeeded, else the message for the operator.
fn judge(status: laravel::Result<std::process::ExitStatus>) -> Result<(), String> {
    match status {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("migrate failed: {status}")),
        Err(error) => Err(error.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt as _;

    #[test]
    fn only_a_successful_child_lets_the_command_go_on() {
        assert_eq!(judge(Ok(std::process::ExitStatus::from_raw(0))), Ok(()));
        // A raw wait status: exit code in the second byte.
        for code in [1, 2, 101] {
            let failed = judge(Ok(std::process::ExitStatus::from_raw(code << 8)));
            assert_eq!(failed, Err(format!("migrate failed: exit status: {code}")));
        }
        let error = judge(Err(laravel::abort_with(500, "migrate: not found")));
        assert!(error.is_err_and(|problem| problem.contains("migrate: not found")));
    }
}
