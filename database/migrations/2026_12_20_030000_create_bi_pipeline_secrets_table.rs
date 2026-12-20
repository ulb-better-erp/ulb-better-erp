//! Secrets of warehouse imports (PIPE-16, #767,
//! `okf/architecture/bi-pipelines.md`). A new table, empty: secrets come
//! from the store command or the demo set, never from a migration. The
//! value is encrypted with the application key (`laravel::crypt`),
//! so the database alone reveals nothing.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("bi_pipeline_secrets", |table| {
            table.id();
            table.string("name").unique();
            table.string("class");
            table.text("value");
            table.foreign_id("updated_by").references("users").restrict_on_delete();
            table.timestamps();
        })
        .await?;
    Ok(())
}
