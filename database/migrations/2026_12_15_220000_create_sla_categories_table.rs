//! The central catalog of request categories (#47, bundle `sla-workflows`,
//! TKT-07, TKT-08): a name, the workflow its tickets run on (none: the one
//! bound to tickets) and its SLA as `jsonb`. Tickets name their category. A
//! new table and a new nullable column; existing data is not touched.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("sla_categories", |table| {
            table.id();
            table.string("name").length(80).unique();
            table.foreign_id("workflow_id").nullable().references("workflows").null_on_delete();
            table.jsonb("sla");
            table.foreign_id("created_by").nullable().references("users").null_on_delete();
            table.timestamps();
        })
        .await?;
    tx.query(
        "ALTER TABLE tickets ADD COLUMN category_id bigint NULL \
         REFERENCES sla_categories (id) ON DELETE SET NULL",
    )
    .statement()
    .await?;
    Ok(())
}
