//! The dataset registry of the BI platform (#370, bundle `bi-platform`,
//! BI-06, `okf/architecture/bi-platform.md`). A new table, empty: datasets
//! come from the CLI or the demo set, never from a migration. Accounts are
//! disabled, never deleted (#8), so the reference to `users` restricts.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bi_datasets", |table| {
            table.id();
            table.string("key").length(64).unique();
            table.string("title").length(200);
            table.text("description");
            // Catalog references of the source services, lowercase, sorted.
            table.jsonb("sources");
            table.foreign_id("created_by").references("users").restrict_on_delete();
            table.timestamps();
        })
        .await
}
