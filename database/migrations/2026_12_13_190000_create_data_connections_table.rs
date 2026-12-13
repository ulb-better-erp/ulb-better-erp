//! Clearances of external connections (#369, `okf/architecture/data-access.md`):
//! one row per connection kind with the class it is cleared for and a
//! pending raise. A new table, empty: a kind without a row has its start
//! clearance (`app::outbox::connections::START`), so a restore into a
//! freshly migrated database still finds it empty.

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
        .await

}
