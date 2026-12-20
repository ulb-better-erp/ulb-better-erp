//! `v4_flag_audits` is append-only by its trigger (#116, 2026-12-09),
//! but the runtime role still held `UPDATE` and `DELETE` from the default
//! privileges: the rule of `okf/ops/database-roles.md` (an append-only
//! table revokes them in its migration) was missed. Found by the generic
//! check in `tests/runtime_role.rs` (every table with an `*_append_only`
//! trigger grants only `SELECT` and `INSERT`), added with #413. Changes no
//! row; the trigger refused these statements already.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.query("REVOKE UPDATE, DELETE, TRUNCATE ON v4_flag_audits FROM ulb_runtime")
        .statement()
        .await?;
    Ok(())
}
