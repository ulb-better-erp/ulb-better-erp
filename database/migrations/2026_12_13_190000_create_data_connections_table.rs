//! Clearances of external connections (#369, `okf/architecture/data-access.md`):
//! one row per connection kind with the class it is cleared for and a
//! pending raise. A new table. The two kinds the platform already sent to
//! before this rule, GitLab and mail, start cleared for V2 [V], so their
//! deliveries go on as before; every other kind starts at V1 (no row).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("data_connections", |table| {
            table.id();
            table.string("kind").length(32).unique();
            table.string("cleared_up_to").length(2);
            table.string("requested_up_to").length(2).nullable();
            table.foreign_id("requested_by").nullable().references("users").null_on_delete();
            table.timestamps();
        })
        .await?;
    tx.query(
        "INSERT INTO data_connections (kind, cleared_up_to, created_at, updated_at) \
         VALUES ('gitlab', 'V2', now(), now()), ('mail', 'V2', now(), now())",
    )
    .statement()
    .await?;
    Ok(())
}
