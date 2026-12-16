//! Health metrics of a service (#93, bundle `service-catalog`, SVC-11): the
//! current set of indicators per service as one `jsonb`, apart from the
//! service row so no read of the catalog carries them. A new table.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("service_health", |table| {
            table.id();
            table.foreign_id("service_id").unique().references("services").cascade_on_delete();
            table.jsonb("indicators");
            table.foreign_id("recorded_by").nullable().references("users").null_on_delete();
            table.timestamps();
        })
        .await?;
    Ok(())
}
